//! The horizon (a shared clock), project memberships as long-term goals with
//! computed checkpoints, and the day colour and streak read from day goals.
use crate::{
    Store, WriteTx,
    guard::{ensure_version, label, not_found},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{Period, Scope, State},
    horizon::{
        self, Colour, DEFAULT_CHECKPOINT_EVERY, EXCUSE_NOTE_MAX, ExcusedDay, Horizon, Kind,
        Membership, Reason, StreakDay, day_colour,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The shortest checkpoint interval: a week.
pub const MIN_CHECKPOINT_EVERY: u32 = 7;
const OUTCOME_MAX: usize = 200;
/// Days of colours read per step while walking the streak back.
const STREAK_CHUNK: u64 = 100;

/// The horizon with Day N and the block of a day. Before Day 1, `day` and
/// `block` are null and `starts_in` counts the days left.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonView {
    #[serde(flatten)]
    pub horizon: Horizon,
    pub day: Option<i64>,
    pub block: Option<i64>,
    pub starts_in: Option<i64>,
}

impl HorizonView {
    pub fn new(horizon: Horizon, today: NaiveDate) -> Self {
        Self {
            day: horizon.block(today).map(|_| horizon.day_number(today)),
            block: horizon.block(today),
            starts_in: horizon.starts_in(today),
            horizon,
        }
    }
}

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

#[derive(Clone, Debug, Serialize)]
pub struct CheckpointView {
    pub goal_day: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
    /// The decision recorded at this checkpoint, if any.
    pub decision: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NextCheckpoint {
    pub goal_day: u32,
    pub date: NaiveDate,
    pub days_left: i64,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// A membership span read as a goal: goal day n of today, its end day (fixed
/// length), its checkpoints and the next one.
#[derive(Clone, Debug, Serialize)]
pub struct MemberView {
    #[serde(flatten)]
    pub membership: Membership,
    pub project: ProjectRef,
    pub goal_day: i64,
    pub ends_on: Option<NaiveDate>,
    /// Every checkpoint of a fixed-length goal; for an open-ended goal those
    /// through today and the next one.
    pub checkpoints: Vec<CheckpointView>,
    pub next_checkpoint: Option<NextCheckpoint>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DueCheckpoint {
    pub membership_id: String,
    pub project: ProjectRef,
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// `horizon.get`: the horizon, its member goals and the checkpoints due for
/// review (goal day reached, no decision yet).
#[derive(Clone, Debug, Serialize)]
pub struct Overview {
    pub horizon: Option<HorizonView>,
    pub members: Vec<MemberView>,
    pub due: Vec<DueCheckpoint>,
}

fn next_checkpoint(m: &Membership, today: NaiveDate) -> Result<Option<NextCheckpoint>, Error> {
    let cps = m.checkpoints();
    cps.next_from(m.goal_day(today))
        .map(|c| {
            let date = m.date_of(c)?;
            Ok(NextCheckpoint {
                goal_day: c,
                date,
                days_left: (date - today).num_days(),
                is_final: cps.is_final(c),
            })
        })
        .transpose()
}

/// The checkpoints of an open span due on `today`, from ALL its stored
/// decisions (`decided`, whatever interval they were made under). An
/// intermediate checkpoint is due when reached (goal day ≥ it), undecided and
/// after the latest decided one: a decision passes the earlier ones. The
/// final checkpoint L is due whenever it is reached and undecided, even past
/// a higher decision made under an older interval.
pub fn due_checkpoints(m: &Membership, decided: &[u32], today: NaiveDate) -> Vec<u32> {
    if m.left_on.is_some() || m.deleted_at.is_some() {
        return Vec::new();
    }
    let cps = m.checkpoints();
    let latest = decided.iter().copied().max().unwrap_or(0);
    cps.through(m.goal_day(today))
        .filter(|c| !decided.contains(c) && (*c > latest || cps.is_final(*c)))
        .collect()
}

/// The checkpoints of a span due on `today`, read with every decision the
/// span has stored. `horizon.get.due`, `checkpoint.pending`,
/// `status.horizon.checkpoints_due` and `checkpoint.review` all read this.
pub fn due_for(store: &Store, m: &Membership, today: NaiveDate) -> Result<Vec<u32>, Error> {
    let decided: Vec<u32> = store
        .checkpoint_decisions(&m.id)?
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    Ok(due_checkpoints(m, &decided, today))
}

pub fn member_view(store: &Store, m: Membership, today: NaiveDate) -> Result<MemberView, Error> {
    let cps = m.checkpoints();
    let n = m.goal_day(today);
    let decisions: BTreeMap<u32, String> = store.checkpoint_decisions(&m.id)?.into_iter().collect();
    let listed: Vec<u32> = if m.length_days.is_some() {
        cps.iter().collect()
    } else {
        cps.through(n).chain(cps.next_from(n.max(0) + 1)).collect()
    };
    let checkpoints = listed
        .into_iter()
        .map(|c| {
            Ok(CheckpointView {
                goal_day: c,
                date: m.date_of(c)?,
                is_final: cps.is_final(c),
                decision: decisions.get(&c).cloned(),
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(MemberView {
        project: project_ref(store, &m.project_id)?,
        goal_day: n,
        ends_on: m.length_days.map(|l| m.date_of(l)).transpose()?,
        checkpoints,
        next_checkpoint: if m.left_on.is_none() {
            next_checkpoint(&m, today)?
        } else {
            None
        },
        membership: m,
    })
}

pub fn get(store: &Store, today: NaiveDate, include_left: bool) -> Result<Overview, Error> {
    store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            return Ok(Overview {
                horizon: None,
                members: vec![],
                due: vec![],
            });
        };
        let members = store
            .memberships(&h.id, include_left)?
            .into_iter()
            .map(|m| member_view(store, m, today))
            .collect::<Result<Vec<_>, _>>()?;
        let mut due = Vec::new();
        for member in members.iter().filter(|m| m.membership.left_on.is_none()) {
            let m = &member.membership;
            let cps = m.checkpoints();
            for c in due_for(store, m, today)? {
                due.push(DueCheckpoint {
                    membership_id: m.id.clone(),
                    project: member.project.clone(),
                    checkpoint: c,
                    date: m.date_of(c)?,
                    is_final: cps.is_final(c),
                });
            }
        }
        due.sort_by_key(|d| d.date);
        Ok(Overview {
            horizon: Some(HorizonView::new(h, today)),
            members,
            due,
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
    pub(crate) fn load(store: &Store, scope: &Scope, settle: Settle) -> Result<Self, Error> {
        let routine = match &scope.item_id {
            Some(id) => Some((
                store.item_history(id)?,
                store.item(id)?.and_then(|item| item.project_id),
            )),
            None => None,
        };
        Ok(Self {
            fixed: if routine.is_some() {
                None
            } else {
                store.goal_scope_project(scope)?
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

fn is_all_work(scope: &Scope) -> bool {
    scope.project_id.is_none() && scope.epic_id.is_none() && scope.item_id.is_none()
}

/// The project that colours a day (`None`: an all-work goal).
pub(crate) type Colouring = Option<String>;

/// The states of the day goals that colour each day in `from..=to` (from
/// Day 1 on), each with the member project it counts for: goals whose scope
/// lay inside a project in the horizon that day, plus all-work day goals.
pub(crate) fn colouring_states(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<NaiveDate, Vec<(Colouring, State)>>, Error> {
    let from = from.max(h.start_day);
    let mut by_day: BTreeMap<NaiveDate, Vec<(Colouring, State)>> = BTreeMap::new();
    if from > to {
        return Ok(by_day);
    }
    let mut day = from;
    while day <= to {
        by_day.insert(day, Vec::new());
        day = day
            .succ_opt()
            .ok_or_else(|| Error::validation("date", "date out of range"))?;
    }
    let members = store.memberships(&h.id, true)?;
    for g in store.goals_between(from, to)? {
        if g.period != Period::Day {
            continue;
        }
        let all_work = is_all_work(&g.scope);
        let project = ScopeProject::load(store, &g.scope, settle)?;
        for (day, state) in crate::goals::day_states(store, &g, from, to)? {
            let counted = if all_work {
                Some(None)
            } else {
                project
                    .on(day)
                    .filter(|p| members.iter().any(|m| m.project_id == *p && m.covers(day)))
                    .map(|p| Some(p.to_owned()))
            };
            if let Some(owner) = counted
                && let Some(states) = by_day.get_mut(&day)
            {
                states.push((owner, state));
            }
        }
    }
    Ok(by_day)
}

/// The colour of each day in `from..=to` (from Day 1 on): the worst state
/// over the day goals active that day whose scope lies inside a project in
/// the horizon that day, plus all-work day goals. Excused days and days
/// without a scoring goal have no colour.
pub fn colours(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<NaiveDate, (Option<Colour>, bool)>, Error> {
    let excused = store.excused_days(from, to)?;
    Ok(colouring_states(store, h, from, to, settle)?
        .into_iter()
        .map(|(day, states)| {
            let colour = if excused.contains(&day) {
                (None, false)
            } else {
                day_colour(states.into_iter().map(|(_, state)| state))
            };
            (day, colour)
        })
        .collect())
}

/// Day N, block, colour and streak of one day.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DaySummary {
    pub day: Option<i64>,
    pub block: Option<i64>,
    pub colour: Option<Colour>,
    pub over: bool,
    pub excused: bool,
    /// The day's excuse (reason and note), also before Day 1.
    pub excuse: Option<ExcusedDay>,
    pub streak: u32,
}

/// The summary of `day` in the active horizon; `None` without one.
pub fn day_summary(
    store: &Store,
    day: NaiveDate,
    settle: Settle,
) -> Result<Option<DaySummary>, Error> {
    let Some(h) = store.active_horizon()? else {
        return Ok(None);
    };
    summary(store, &h, day, settle).map(Some)
}

pub(crate) fn summary(
    store: &Store,
    h: &Horizon,
    day: NaiveDate,
    settle: Settle,
) -> Result<DaySummary, Error> {
    let excuse = store.excused_day(day)?;
    if day < h.start_day {
        return Ok(DaySummary {
            excused: excuse.is_some(),
            excuse,
            ..DaySummary::default()
        });
    }
    let (colour, over) = colours(store, h, day, day, settle)?
        .remove(&day)
        .unwrap_or_default();
    let excused = excuse.is_some();
    let today = StreakDay { colour, excused };
    Ok(DaySummary {
        day: Some(h.day_number(day)),
        block: h.block(day),
        colour,
        over,
        excused,
        excuse,
        streak: streak(store, h, day, today, settle)?,
    })
}

/// Closed days are read back from the day before `day` in chunks until a red
/// one or Day 1.
fn streak(
    store: &Store,
    h: &Horizon,
    day: NaiveDate,
    today: StreakDay,
    settle: Settle,
) -> Result<u32, Error> {
    let mut closed = Vec::new();
    let mut end = day.pred_opt();
    while let Some(to) = end.filter(|d| *d >= h.start_day) {
        let from = to
            .checked_sub_days(Days::new(STREAK_CHUNK - 1))
            .unwrap_or(h.start_day)
            .max(h.start_day);
        let excused = store.excused_days(from, to)?;
        let chunk = colours(store, h, from, to, settle)?;
        let mut red = false;
        for (d, (colour, _)) in chunk.into_iter().rev() {
            red = colour == Some(Colour::Red) && !excused.contains(&d);
            closed.push(StreakDay {
                colour,
                excused: excused.contains(&d),
            });
            if red {
                break;
            }
        }
        if red {
            break;
        }
        end = from.pred_opt();
    }
    Ok(horizon::streak(today, closed))
}

/// What `status.get` adds: the horizon clock with the nearest checkpoint,
/// today's colour and the streak.
#[derive(Clone, Debug, Serialize)]
pub struct StatusHorizon {
    pub id: String,
    pub start_day: NaiveDate,
    pub block_days: u32,
    pub day: Option<i64>,
    pub block: Option<i64>,
    pub starts_in: Option<i64>,
    pub next_checkpoint: Option<StatusCheckpoint>,
    /// Checkpoints due for review over every open span (`horizon.get.due`'s
    /// length): reached, undecided and after the span's latest decision.
    pub checkpoints_due: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct StatusCheckpoint {
    pub membership_id: String,
    pub project: ProjectRef,
    pub goal_day: u32,
    pub date: NaiveDate,
    pub days_left: i64,
    #[serde(rename = "final")]
    pub is_final: bool,
}

pub struct StatusParts {
    pub horizon: Option<StatusHorizon>,
    pub summary: DaySummary,
}

pub fn status(store: &Store, today: NaiveDate, settle: Settle) -> Result<StatusParts, Error> {
    store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            let excuse = store.excused_day(today)?;
            return Ok(StatusParts {
                horizon: None,
                summary: DaySummary {
                    excused: excuse.is_some(),
                    excuse,
                    ..DaySummary::default()
                },
            });
        };
        let mut nearest: Option<StatusCheckpoint> = None;
        let mut checkpoints_due = 0;
        for m in store.memberships(&h.id, false)? {
            checkpoints_due += due_for(store, &m, today)?.len();
            if let Some(next) = next_checkpoint(&m, today)?
                && nearest.as_ref().is_none_or(|n| next.date < n.date)
            {
                nearest = Some(StatusCheckpoint {
                    membership_id: m.id.clone(),
                    project: project_ref(store, &m.project_id)?,
                    goal_day: next.goal_day,
                    date: next.date,
                    days_left: next.days_left,
                    is_final: next.is_final,
                });
            }
        }
        let summary = summary(store, &h, today, settle)?;
        Ok(StatusParts {
            horizon: Some(StatusHorizon {
                id: h.id.clone(),
                start_day: h.start_day,
                block_days: h.block_days,
                day: summary.day,
                block: summary.block,
                starts_in: h.starts_in(today),
                next_checkpoint: nearest,
                checkpoints_due,
            }),
            summary,
        })
    })
}

/// The horizon and the memberships a write changed.
#[derive(Default)]
pub struct Written {
    pub horizon: Option<Horizon>,
    pub memberships: Vec<Membership>,
    pub removed: Vec<String>,
}

/// Creates the horizon, or edits it before Day 1. Moving the start moves
/// every member span that joined on the old start, and any that would
/// begin before the new one, to the new start.
pub fn set(
    tx: &WriteTx<'_>,
    start_day: Option<NaiveDate>,
    block_days: Option<u32>,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Written, Error> {
    let Some(mut h) = tx.active_horizon()? else {
        let start_day = start_day
            .ok_or_else(|| Error::validation("start_day", "a new horizon needs its start day"))?;
        let mut h = Horizon {
            id: ids.new_id(),
            start_day,
            block_days: block_days.unwrap_or(100),
            ended_on: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            version: 1,
        };
        tx.put_horizon(&mut h)?;
        return Ok(Written {
            horizon: Some(h),
            ..Written::default()
        });
    };
    ensure_version("horizon", &h.id, h.version, expected)?;
    let old_start = h.start_day;
    let start_day = start_day.unwrap_or(old_start);
    let block_days = block_days.unwrap_or(h.block_days);
    if start_day == old_start && block_days == h.block_days {
        return Ok(Written {
            horizon: Some(h),
            ..Written::default()
        });
    }
    if today >= old_start {
        return Err(Error::validation(
            if start_day != old_start {
                "start_day"
            } else {
                "block_days"
            },
            "the horizon has started; its start day and blocks no longer change",
        ));
    }
    h.start_day = start_day;
    h.block_days = block_days;
    h.updated_at = now;
    tx.put_horizon(&mut h)?;
    let mut memberships = Vec::new();
    for mut m in tx.memberships(&h.id, true)? {
        if m.joined_on == old_start || m.joined_on < start_day {
            let joined = start_day;
            if m.left_on.is_some_and(|left| left < joined) {
                return Err(Error::validation(
                    "start_day",
                    "a member span would end before the new start",
                ));
            }
            if m.joined_on != joined {
                m.joined_on = joined;
                m.updated_at = now;
                tx.put_membership(&mut m)?;
                memberships.push(m);
            }
        }
    }
    Ok(Written {
        horizon: Some(h),
        memberships,
        removed: vec![],
    })
}

fn active(tx: &Store) -> Result<Horizon, Error> {
    tx.active_horizon()?
        .ok_or_else(|| Error::validation("horizon", "set the horizon first (horizon.set)"))
}

fn outcome(value: Option<String>) -> Result<Option<String>, Error> {
    value
        .filter(|v| !v.trim().is_empty())
        .map(|v| label("outcome", &v, OUTCOME_MAX))
        .transpose()
}

fn every(value: Option<u32>) -> Result<u32, Error> {
    let every = value.unwrap_or(DEFAULT_CHECKPOINT_EVERY);
    if every < MIN_CHECKPOINT_EVERY {
        return Err(Error::validation(
            "checkpoint_every",
            "checkpoints come every 7 to 36500 goal days",
        ));
    }
    horizon::validate_every(every)?;
    Ok(every)
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewMembership {
    pub project_id: String,
    pub kind: Kind,
    #[serde(default)]
    pub outcome: Option<String>,
    /// Omitted or null: open-ended.
    #[serde(default)]
    pub length_days: Option<u32>,
    #[serde(default)]
    pub checkpoint_every: Option<u32>,
    /// The goal's day 1; defaults to today or the horizon's Day 1 if later.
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
    let h = active(tx)?;
    crate::projects::active(tx, &new.project_id)?;
    if tx.open_membership(&h.id, &new.project_id)?.is_some() {
        return Err(Error::validation(
            "project_id",
            "the project is already in the horizon",
        ));
    }
    let joined_on = new.joined_on.unwrap_or(today.max(h.start_day));
    if joined_on < h.start_day {
        return Err(Error::validation(
            "joined_on",
            "a goal starts on or after the horizon's Day 1",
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
    horizon::validate_length(new.length_days)?;
    let mut m = Membership {
        id: ids.new_id(),
        horizon_id: h.id.clone(),
        project_id: new.project_id,
        kind: new.kind,
        outcome: outcome(new.outcome)?,
        joined_on,
        length_days: new.length_days,
        checkpoint_every: every(new.checkpoint_every)?,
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

/// Exactly one of the span's `id` or its project's `project_id` (the open span).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemberTarget {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
}

fn open_span(store: &Store, target: &MemberTarget) -> Result<Membership, Error> {
    let m = match (&target.id, &target.project_id) {
        (Some(id), None) => store
            .membership(id)?
            .filter(|m| m.deleted_at.is_none())
            .ok_or_else(|| not_found("membership", id))?,
        (None, Some(project)) => {
            let h = active(store)?;
            store
                .open_membership(&h.id, project)?
                .ok_or_else(|| not_found("membership", project))?
        }
        _ => {
            return Err(Error::validation(
                "id",
                "give exactly one of id or project_id",
            ));
        }
    };
    if m.left_on.is_some() {
        return Err(Error::validation("id", "the project has left the horizon"));
    }
    Ok(m)
}

/// Edited in place: none of these fields scores a period.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MembershipChanges {
    #[serde(default)]
    pub kind: Option<Kind>,
    /// `null` clears the outcome.
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub outcome: Option<Option<String>>,
    /// `null` makes the goal open-ended.
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub length_days: Option<Option<u32>>,
    #[serde(default)]
    pub checkpoint_every: Option<u32>,
    #[serde(default)]
    pub position: Option<i64>,
}

pub fn edit(
    tx: &WriteTx<'_>,
    target: &MemberTarget,
    changes: MembershipChanges,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<Membership, Error> {
    let mut m = open_span(tx, target)?;
    ensure_version("membership", &m.id, m.version, expected)?;
    if let Some(kind) = changes.kind {
        m.kind = kind;
    }
    if let Some(value) = changes.outcome {
        m.outcome = outcome(value)?;
    }
    if let Some(length) = changes.length_days {
        horizon::validate_length(length)?;
        // The final checkpoint must come after every decided one: a goal
        // cannot end on or before a checkpoint already reviewed.
        let highest = tx
            .checkpoint_decisions(&m.id)?
            .into_iter()
            .map(|(c, _)| c)
            .max();
        if let (Some(l), Some(highest)) = (length, highest)
            && l <= highest
        {
            return Err(Error::validation(
                "length_days",
                format!(
                    "checkpoint {highest} is already decided: the goal lasts longer than {highest} days"
                ),
            ));
        }
        m.length_days = length;
    }
    if let Some(value) = changes.checkpoint_every {
        m.checkpoint_every = every(Some(value))?;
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
    let mut m = open_span(tx, target)?;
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

/// Excuses `day` (sick, travel, other), or changes the reason and note of
/// its excuse. An excused day is neutral for every day goal and skipped by
/// the streak; week and month goals scale their tiers by the non-excused
/// share of the period. Work done that day still counts in every total.
#[allow(clippy::too_many_arguments)]
pub fn excuse(
    tx: &WriteTx<'_>,
    day: NaiveDate,
    reason: Reason,
    note: Option<String>,
    expected: Option<i64>,
    now: DateTime<Utc>,
    ids: &dyn IdGenerator,
) -> Result<ExcusedDay, Error> {
    let note = note
        .filter(|n| !n.trim().is_empty())
        .map(|n| label("note", &n, EXCUSE_NOTE_MAX))
        .transpose()?;
    let mut x = match tx.excused_day(day)? {
        Some(x) => {
            ensure_version("excused day", &x.id, x.version, expected)?;
            x
        }
        None => ExcusedDay {
            id: ids.new_id(),
            day,
            reason,
            note: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            version: 1,
        },
    };
    x.reason = reason;
    x.note = note;
    x.updated_at = now;
    tx.put_excused_day(&mut x)?;
    Ok(x)
}

/// Removes the excuse of `day`; returns its id.
pub fn unexcuse(
    tx: &WriteTx<'_>,
    day: NaiveDate,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<String, Error> {
    let mut x = tx
        .excused_day(day)?
        .ok_or_else(|| not_found("excused day", &day.to_string()))?;
    ensure_version("excused day", &x.id, x.version, expected)?;
    x.updated_at = now;
    x.deleted_at = Some(now);
    tx.put_excused_day(&mut x)?;
    Ok(x.id)
}
