//! Checkpoint reviews: one review per horizon checkpoint decides about each
//! goal of that horizon (`keep` / `adjust` / `end` / `replace`), with a note,
//! the focus project until the next review and, at the final checkpoint, the
//! horizon decision (`renew` starts a successor horizon the next day with
//! copies of the active goals; `end` ends it on its last day).
use crate::{
    Store, WriteTx,
    config::Config,
    goals::{self, GoalEdit, StateCounts, Tiers},
    guard::{ensure_version, not_found},
    horizon::{self, HorizonView, ProjectRef, Written, due_for, horizon_view, project_ref},
    reports::{Adherence, DayColours, Minutes, horizon_tests},
};
use chrono::{DateTime, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{Goal, GoalView, Kind, Period},
    horizon::{
        CheckpointDecision, CheckpointReview, Decision, Horizon, HorizonDecision, OutcomeTest,
        REVIEW_NOTE_MAX, validate_length,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A recorded decision with its goal: the goal's label (its include list,
/// or "All work"), kind and period, and the tiers an `adjust` applied.
#[derive(Clone, Debug, Serialize)]
pub struct DecisionView {
    pub goal_id: String,
    pub label: String,
    pub kind: Option<Kind>,
    pub period: Period,
    pub decision: Decision,
    pub note: Option<String>,
    pub floor: Option<f64>,
    pub target: Option<f64>,
    pub ceiling: Option<f64>,
}

/// A goal's label: its include labels joined with " + ", or "All work".
fn goal_label(store: &Store, g: &Goal) -> Result<String, Error> {
    let view = store.goal_scope_view(&g.current_scope())?;
    let labels: Vec<&str> = view.include.iter().map(|t| t.label.as_str()).collect();
    Ok(if labels.is_empty() {
        "All work".to_owned()
    } else {
        labels.join(" + ")
    })
}

/// A checkpoint review as clients read it.
#[derive(Clone, Debug, Serialize)]
pub struct ReviewView {
    pub id: String,
    pub horizon_id: String,
    pub horizon_name: String,
    pub checkpoint: u32,
    /// The date of the checkpoint (horizon day `checkpoint`).
    pub date: NaiveDate,
    /// The checkpoint is the horizon's final one under its current length.
    #[serde(rename = "final")]
    pub is_final: bool,
    /// The day the review was held.
    pub day: NaiveDate,
    pub note: Option<String>,
    pub focus_project_id: Option<String>,
    pub focus_project: Option<ProjectRef>,
    pub horizon_decision: Option<HorizonDecision>,
    pub renew_length_days: Option<u32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
    pub decisions: Vec<DecisionView>,
}

pub fn review_view(store: &Store, r: CheckpointReview) -> Result<ReviewView, Error> {
    let h = store
        .horizon(&r.horizon_id)?
        .ok_or_else(|| not_found("horizon", &r.horizon_id))?;
    let decisions = r
        .decisions
        .into_iter()
        .map(|d| {
            let g = store
                .goal(&d.goal_id)?
                .ok_or_else(|| not_found("goal", &d.goal_id))?;
            Ok(DecisionView {
                label: goal_label(store, &g)?,
                kind: g.kind,
                period: g.period,
                goal_id: d.goal_id,
                decision: d.decision,
                note: d.note,
                floor: d.floor,
                target: d.target,
                ceiling: d.ceiling,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(ReviewView {
        focus_project: r
            .focus_project_id
            .as_deref()
            .map(|id| project_ref(store, id))
            .transpose()?,
        date: h.date_of(r.checkpoint)?,
        is_final: h.checkpoints().is_final(r.checkpoint),
        horizon_name: h.name,
        id: r.id,
        horizon_id: r.horizon_id,
        checkpoint: r.checkpoint,
        day: r.day,
        note: r.note,
        focus_project_id: r.focus_project_id,
        horizon_decision: r.horizon_decision,
        renew_length_days: r.renew_length_days,
        created_at: r.created_at,
        updated_at: r.updated_at,
        deleted_at: r.deleted_at,
        version: r.version,
        decisions,
    })
}

/// `checkpoint.reviews`: live reviews of one horizon or of every horizon,
/// newest first.
pub fn reviews(store: &Store, horizon_id: Option<&str>) -> Result<Vec<ReviewView>, Error> {
    store.read_snapshot(|store| {
        if let Some(id) = horizon_id {
            horizon::find(store, id)?;
        }
        store
            .checkpoint_reviews(horizon_id)?
            .into_iter()
            .map(|r| review_view(store, r))
            .collect()
    })
}

/// The checkpoint before the one under review.
#[derive(Clone, Debug, Serialize)]
pub struct PreviousCheckpoint {
    pub checkpoint: u32,
    pub date: NaiveDate,
    pub review_id: Option<String>,
}

/// One goal of the horizon in the review: its view on the checkpoint day
/// (or today, if earlier) and the states of its scored periods in the
/// window.
#[derive(Clone, Debug, Serialize)]
pub struct PendingGoal {
    #[serde(flatten)]
    pub goal: GoalView,
    pub counts: StateCounts,
}

#[derive(Clone, Debug, Serialize)]
pub struct LastReview {
    pub id: String,
    pub checkpoint: u32,
    pub day: NaiveDate,
}

/// One horizon waiting for its review: the latest due checkpoint, the earlier
/// due ones it passes, the decisions allowed and the window since the
/// previous checkpoint (Day 1 at the first).
#[derive(Clone, Debug, Serialize)]
pub struct PendingHorizon {
    pub horizon: HorizonView,
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Earlier due checkpoints that pass with this one.
    pub passed: Vec<u32>,
    /// Allowed per goal.
    pub decisions: Vec<Decision>,
    /// Required at the final checkpoint, empty elsewhere.
    pub horizon_decisions: Vec<HorizonDecision>,
    pub previous: Option<PreviousCheckpoint>,
    /// The window: the day after the previous checkpoint (or Day 1) through
    /// this checkpoint's date.
    pub since: NaiveDate,
    /// The horizon's day colours in the window (its own day goals).
    pub adherence: Adherence,
    /// The focus chosen at the horizon's last review, until the next one.
    pub focus: Option<ProjectRef>,
    pub last_review: Option<LastReview>,
    /// The horizon's goals live in the window and not ended before it, in
    /// position order.
    pub goals: Vec<PendingGoal>,
    /// Outcome-test sessions on the horizon's projects in the window and in
    /// the previous window.
    pub tests: Vec<OutcomeTest>,
    pub previous_tests: Vec<OutcomeTest>,
    /// All-work minutes in the window (`stats.table`).
    pub all_work_minutes: i64,
}

/// `checkpoint.pending`: every horizon with a checkpoint due (or one).
#[derive(Clone, Debug, Serialize)]
pub struct Pending {
    pub day: NaiveDate,
    /// Some checkpoint is due: a review is offered.
    pub available: bool,
    pub horizons: Vec<PendingHorizon>,
}

const ALL_DECISIONS: [Decision; 4] = [
    Decision::Keep,
    Decision::Adjust,
    Decision::End,
    Decision::Replace,
];

/// The days from the one after checkpoint `start` (Day 1 without one)
/// through checkpoint `end`.
fn window(h: &Horizon, start: Option<u32>, end: u32) -> Result<(NaiveDate, NaiveDate), Error> {
    let from = match start {
        Some(c) => h.date_of(c + 1)?,
        None => h.start_day,
    };
    Ok((from, h.date_of(end)?))
}

pub fn pending(
    store: &Store,
    config: &Config,
    today: NaiveDate,
    horizon_id: Option<&str>,
) -> Result<Pending, Error> {
    let mut page = store.read_snapshot(|store| {
        let horizons = match horizon_id {
            Some(id) => vec![horizon::find(store, id)?],
            None => store.horizons(false)?,
        };
        let mut out = Vec::new();
        for h in horizons {
            let due = due_for(store, &h, today)?;
            let Some((&checkpoint, passed)) = due.split_last() else {
                continue;
            };
            let cps = h.checkpoints();
            let before: Vec<u32> = cps.iter().take_while(|c| *c < checkpoint).collect();
            let prev = before.last().copied();
            let (since, date) = window(&h, prev, checkpoint)?;
            let reviews = store.checkpoint_reviews(Some(&h.id))?;
            let previous_window = prev
                .map(|p| window(&h, before.iter().rev().nth(1).copied(), p))
                .transpose()?;
            let colouring = DayColours::load(store, since, date)?;
            let at = date.min(today);
            let mut goals = Vec::new();
            for g in store.horizon_goals(&h.id, true)? {
                if g.starts_on > date || g.ends_on.is_some_and(|end| end < since) {
                    continue;
                }
                let mut counts = StateCounts::default();
                for (_, _, state) in goals::scored_states(store, &g, since, at)? {
                    counts.add(state);
                }
                goals.push(PendingGoal {
                    goal: goals::view(store, g, at)?,
                    counts,
                });
            }
            let tests = horizon_tests(store, &h, since, at, today)?;
            let previous_tests = match previous_window {
                Some((a, b)) => horizon_tests(store, &h, a, b, today)?,
                None => vec![],
            };
            let last = reviews.first();
            let is_final = cps.is_final(checkpoint);
            out.push(PendingHorizon {
                checkpoint,
                date,
                is_final,
                passed: passed.to_vec(),
                decisions: ALL_DECISIONS.to_vec(),
                horizon_decisions: if is_final {
                    vec![HorizonDecision::Renew, HorizonDecision::End]
                } else {
                    vec![]
                },
                previous: prev
                    .map(|p| {
                        Ok::<_, Error>(PreviousCheckpoint {
                            checkpoint: p,
                            date: h.date_of(p)?,
                            review_id: reviews
                                .iter()
                                .find(|r| r.checkpoint == p)
                                .map(|r| r.id.clone()),
                        })
                    })
                    .transpose()?,
                since,
                adherence: colouring.in_horizon(&h.id, since, date).into(),
                focus: last
                    .and_then(|r| r.focus_project_id.as_deref())
                    .map(|id| project_ref(store, id))
                    .transpose()?,
                last_review: last.map(|r| LastReview {
                    id: r.id.clone(),
                    checkpoint: r.checkpoint,
                    day: r.day,
                }),
                goals,
                tests,
                previous_tests,
                all_work_minutes: 0,
                horizon: horizon_view(store, h, today)?,
            });
        }
        Ok(Pending {
            day: today,
            available: !out.is_empty(),
            horizons: out,
        })
    })?;
    // `stats.table` reads its own snapshot.
    for h in &mut page.horizons {
        h.all_work_minutes = Minutes::load_span(store, config, today, h.since, h.date)?.all_work;
    }
    Ok(page)
}

/// One goal's decision in a review. An `adjust` may give new tiers
/// (`target`, with optional `floor` / `ceiling`), applied like `goal.edit`
/// from the current period.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionInput {
    pub goal_id: String,
    pub decision: Decision,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub floor: Option<f64>,
    #[serde(default)]
    pub target: Option<f64>,
    #[serde(default)]
    pub ceiling: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewReview {
    pub horizon_id: String,
    pub checkpoint: u32,
    #[serde(default)]
    pub horizon_decision: Option<HorizonDecision>,
    /// The successor's length with `renew` (default: the same length).
    #[serde(default)]
    pub renew_length_days: Option<u32>,
    /// The successor is open-ended.
    #[serde(default)]
    pub renew_open: bool,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub focus_project_id: Option<String>,
    #[serde(default)]
    pub decisions: Vec<DecisionInput>,
}

/// What a review wrote: the review, the horizons it ended or created and
/// the goals it adjusted, ended or copied.
pub struct Reviewed {
    pub review: ReviewView,
    pub written: Written,
}

fn review_note(value: Option<String>) -> Result<Option<String>, Error> {
    let Some(value) = value else { return Ok(None) };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > REVIEW_NOTE_MAX {
        return Err(Error::validation(
            "note",
            "note must be at most 5000 characters",
        ));
    }
    if value.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Error::validation(
            "note",
            "note must not contain control characters",
        ));
    }
    Ok(Some(value.to_owned()))
}

fn focus(store: &Store, id: Option<String>) -> Result<Option<String>, Error> {
    if let Some(id) = &id {
        crate::projects::find(store, id)?;
    }
    Ok(id)
}

/// Checks decisions: each names a live goal of the horizon, once; tiers go
/// with `adjust` only. With `active_only` (a new review), a decision that
/// changes the goal (`end`, `replace`, `adjust` with tiers) needs it active.
fn decisions(
    store: &Store,
    h: &Horizon,
    inputs: Vec<DecisionInput>,
    active_only: bool,
) -> Result<Vec<(Goal, CheckpointDecision)>, Error> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in inputs {
        if !seen.insert(d.goal_id.clone()) {
            return Err(Error::validation(
                "decisions",
                "one decision per goal in a review",
            ));
        }
        let g = store
            .goal(&d.goal_id)?
            .filter(|g| g.deleted_at.is_none() && g.horizon_id == h.id)
            .ok_or_else(|| not_found("goal", &d.goal_id))?;
        let tiers = d.floor.is_some() || d.target.is_some() || d.ceiling.is_some();
        if tiers && d.decision != Decision::Adjust {
            return Err(Error::validation(
                "decisions",
                "only an adjust decision carries tiers",
            ));
        }
        if d.target.is_none() && tiers {
            return Err(Error::validation(
                "target",
                "a tier edit gives the full tier",
            ));
        }
        if active_only && (tiers || d.decision.closes()) && g.ends_on.is_some() {
            return Err(Error::validation("goal_id", "the goal has ended"));
        }
        let note = crate::guard::note(d.note)?;
        out.push((
            g,
            CheckpointDecision {
                goal_id: d.goal_id,
                decision: d.decision,
                note,
                floor: d.floor,
                target: d.target,
                ceiling: d.ceiling,
            },
        ));
    }
    Ok(out)
}

/// Keeps the last view of each goal in `written.goals`.
fn dedupe(written: &mut Written) {
    let mut seen = BTreeSet::new();
    let mut goals: Vec<GoalView> = std::mem::take(&mut written.goals)
        .into_iter()
        .rev()
        .filter(|g| seen.insert(g.goal.id.clone()))
        .collect();
    goals.reverse();
    written.goals = goals;
}

/// Saves the review of one due checkpoint of a horizon. Per goal: `keep`
/// only records; `adjust` records and applies its tiers (if given) from the
/// current period; `end` and `replace` end the goal (the replacement is added
/// separately). At the final checkpoint the horizon decision is required:
/// `end` ends the horizon and its goals on its last day, `renew` also starts a
/// successor the next day with the same name, outcome, interval and blocks
/// and copies of the goals still active.
pub fn review(
    tx: &WriteTx<'_>,
    new: NewReview,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Reviewed, Error> {
    let mut h = horizon::find(tx, &new.horizon_id)?;
    if !due_for(tx, &h, today)?.contains(&new.checkpoint) {
        return Err(Error::validation(
            "checkpoint",
            format!(
                "checkpoint {} of this horizon is not due for review",
                new.checkpoint
            ),
        ));
    }
    let is_final = h.checkpoints().is_final(new.checkpoint);
    match (is_final, new.horizon_decision) {
        (true, None) => {
            return Err(Error::validation(
                "horizon_decision",
                "the final checkpoint renews or ends the horizon",
            ));
        }
        (false, Some(_)) => {
            return Err(Error::validation(
                "horizon_decision",
                "only the final checkpoint renews or ends the horizon",
            ));
        }
        _ => {}
    }
    let renewing = new.horizon_decision == Some(HorizonDecision::Renew);
    if !renewing && (new.renew_open || new.renew_length_days.is_some()) {
        return Err(Error::validation(
            "renew_length_days",
            "renew_length_days and renew_open go with a renew decision",
        ));
    }
    if new.renew_open && new.renew_length_days.is_some() {
        return Err(Error::validation(
            "renew_length_days",
            "give a length or open-ended, not both",
        ));
    }
    let renew_length = if new.renew_open {
        None
    } else {
        new.renew_length_days.or(h.length_days)
    };
    validate_length(renew_length)?;
    let note = review_note(new.note)?;
    let focus_project_id = focus(tx, new.focus_project_id)?;
    let checked = decisions(tx, &h, new.decisions, true)?;
    let last_day = h.date_of(new.checkpoint)?;
    let mut written = Written::default();
    let mut recorded = Vec::new();
    for (g, d) in checked {
        if let Some(target) = d.target {
            let changes = GoalEdit {
                tiers: Some(Tiers {
                    floor: d.floor,
                    target,
                    ceiling: d.ceiling,
                }),
                ..GoalEdit::default()
            };
            written
                .goals
                .push(goals::edit(tx, &g.id, changes, None, now, today)?.goal);
        }
        if d.decision.closes() {
            let view = if is_final {
                let ended = goals::end_with_horizon(tx, g, last_day, now)?;
                goals::view(tx, ended, today)?
            } else {
                goals::end(tx, &g.id, None, today, now)?
            };
            written.goals.push(view);
        }
        recorded.push(d);
    }
    if let Some(decision) = new.horizon_decision {
        let carried: Vec<Goal> = tx.horizon_goals(&h.id, false)?;
        h.ended_on = Some(last_day);
        h.updated_at = now;
        for g in carried.clone() {
            let ended = goals::end_with_horizon(tx, g, last_day, now)?;
            written.goals.push(goals::view(tx, ended, today)?);
        }
        tx.put_horizon(&mut h)?;
        written.horizons.push(h.clone());
        if decision == HorizonDecision::Renew {
            let start = last_day
                .succ_opt()
                .ok_or_else(|| Error::validation("checkpoint", "date out of range"))?;
            let mut next = Horizon {
                id: ids.new_id(),
                start_day: start,
                length_days: renew_length,
                ended_on: None,
                created_at: now,
                updated_at: now,
                deleted_at: None,
                version: 1,
                ..h.clone()
            };
            tx.put_horizon(&mut next)?;
            crate::horizon::copy_projects(tx, &h.id, &next.id, start)?;
            for g in carried {
                // The latest tiers (an adjust above included) carry over.
                let g = tx.goal(&g.id)?.ok_or_else(|| not_found("goal", &g.id))?;
                match goals::copy_into(tx, &g, &next.id, start, now, ids) {
                    Ok(copy) => written.goals.push(goals::view(tx, copy, today)?),
                    // A goal whose project, epic or routine is gone is not copied.
                    Err(Error::Validation { .. } | Error::NotFound { .. }) => {}
                    Err(e) => return Err(e),
                }
            }
            written.horizons.push(next);
        }
    }
    dedupe(&mut written);
    let mut r = CheckpointReview {
        id: ids.new_id(),
        horizon_id: h.id.clone(),
        checkpoint: new.checkpoint,
        day: today,
        note,
        focus_project_id,
        horizon_decision: new.horizon_decision,
        renew_length_days: if renewing { renew_length } else { None },
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
        decisions: recorded,
    };
    tx.put_checkpoint_review(&mut r)?;
    // Read back: decisions in goal order.
    let r = live_review(tx, &r.id)?;
    Ok(Reviewed {
        review: review_view(tx, r)?,
        written,
    })
}

/// A review edit rewrites only what the review records: goals it adjusted
/// or ended, the horizon it ended and a successor it created stay (each is
/// edited on its own); tiers in edited decisions are recorded, not applied.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReviewChanges {
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub note: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub focus_project_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub horizon_decision: Option<Option<HorizonDecision>>,
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub renew_length_days: Option<Option<u32>>,
    /// Replaces every decision of the review.
    #[serde(default)]
    pub decisions: Option<Vec<DecisionInput>>,
}

fn live_review(store: &Store, id: &str) -> Result<CheckpointReview, Error> {
    store
        .checkpoint_review(id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| not_found("checkpoint review", id))
}

pub fn edit(
    tx: &WriteTx<'_>,
    id: &str,
    changes: ReviewChanges,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<ReviewView, Error> {
    let mut r = live_review(tx, id)?;
    ensure_version("checkpoint review", &r.id, r.version, expected)?;
    let h = horizon::find(tx, &r.horizon_id)?;
    if let Some(note) = changes.note {
        r.note = review_note(note)?;
    }
    if let Some(focus_id) = changes.focus_project_id {
        r.focus_project_id = focus(tx, focus_id)?;
    }
    if let Some(decision) = changes.horizon_decision {
        r.horizon_decision = decision;
    }
    if let Some(length) = changes.renew_length_days {
        validate_length(length)?;
        r.renew_length_days = length;
    }
    if r.horizon_decision != Some(HorizonDecision::Renew) {
        r.renew_length_days = None;
    }
    if let Some(inputs) = changes.decisions {
        r.decisions = decisions(tx, &h, inputs, false)?
            .into_iter()
            .map(|(_, d)| d)
            .collect();
    }
    r.updated_at = now;
    tx.put_checkpoint_review(&mut r)?;
    review_view(tx, live_review(tx, &r.id)?)
}

/// Deletes a review (soft delete). Only the record goes: a successor horizon
/// its `renew` created and goals it changed stay. Its checkpoint can be due
/// again while the horizon runs.
pub fn remove(
    tx: &WriteTx<'_>,
    id: &str,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<String, Error> {
    let mut r = live_review(tx, id)?;
    ensure_version("checkpoint review", &r.id, r.version, expected)?;
    r.updated_at = now;
    r.deleted_at = Some(now);
    tx.put_checkpoint_review(&mut r)?;
    Ok(r.id)
}
