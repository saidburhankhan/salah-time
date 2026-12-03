//! Checkpoint reviews: one review per horizon checkpoint covers every project
//! attached to that horizon, with a note, the focus project until the next
//! review and, at the final checkpoint, the horizon decision (`renew` starts
//! a successor horizon the next day; `end` ends it on its last day).
use crate::{
    Store, WriteTx,
    config::Config,
    guard::{ensure_version, not_found},
    horizon::{self, HorizonView, ProjectRef, Settle, Written, due_for, horizon_view, project_ref},
    reports::{Adherence, DayColours, Minutes},
};
use chrono::{DateTime, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    horizon::{
        CheckpointDecision, CheckpointReview, Decision, Horizon, HorizonDecision, Kind, Membership,
        OutcomeTest, REVIEW_NOTE_MAX, validate_length,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A recorded decision with its project.
#[derive(Clone, Debug, Serialize)]
pub struct DecisionView {
    pub membership_id: String,
    pub project: ProjectRef,
    pub decision: Decision,
    pub note: Option<String>,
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
            let m = store
                .membership(&d.membership_id)?
                .ok_or_else(|| not_found("membership", &d.membership_id))?;
            Ok(DecisionView {
                project: project_ref(store, &m.project_id)?,
                membership_id: d.membership_id,
                decision: d.decision,
                note: d.note,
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

/// One attached project in the review: the window's adherence, minutes and
/// outcome-test values, next to the previous window's test values.
#[derive(Clone, Debug, Serialize)]
pub struct PendingProject {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    pub joined_on: NaiveDate,
    pub adherence: Adherence,
    /// Every session stored on the project in the window (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    pub tests: Vec<OutcomeTest>,
    pub previous_tests: Vec<OutcomeTest>,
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
    /// Allowed per project.
    pub decisions: Vec<Decision>,
    /// Required at the final checkpoint, empty elsewhere.
    pub horizon_decisions: Vec<HorizonDecision>,
    pub previous: Option<PreviousCheckpoint>,
    /// The window: the day after the previous checkpoint (or Day 1) through
    /// this checkpoint's date.
    pub since: NaiveDate,
    /// The horizon's day colours in the window (its projects and all work).
    pub adherence: Adherence,
    /// The focus chosen at the horizon's last review, until the next one.
    pub focus: Option<ProjectRef>,
    pub last_review: Option<LastReview>,
    pub projects: Vec<PendingProject>,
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
    let settle = Settle::new(config, today);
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
            let colouring = DayColours::load(store, since, date, settle)?;
            let mut projects = Vec::new();
            for m in store.memberships(&h.id, false)? {
                let from = since.max(m.joined_on);
                projects.push(PendingProject {
                    adherence: colouring
                        .project(&m.project_id, Some(&h.id), from, date)
                        .into(),
                    minutes: 0,
                    sessions: 0,
                    tests: store.outcome_tests(from, date, Some(&m.project_id))?,
                    previous_tests: match previous_window {
                        Some((a, b)) => store.outcome_tests(a, b, Some(&m.project_id))?,
                        None => vec![],
                    },
                    project: project_ref(store, &m.project_id)?,
                    membership_id: m.id,
                    kind: m.kind,
                    joined_on: m.joined_on,
                });
            }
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
                projects,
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
        let minutes = Minutes::load_span(store, config, today, h.since, h.date)?;
        for p in &mut h.projects {
            (p.minutes, p.sessions, _) = minutes.of(&p.project.id);
        }
    }
    Ok(page)
}

/// One project's decision in a review.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionInput {
    pub membership_id: String,
    pub decision: Decision,
    #[serde(default)]
    pub note: Option<String>,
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
/// the spans it closed or opened.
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

/// Checks decisions: each names a span of the horizon (open ones only with
/// `open_only`), once.
fn decisions(
    store: &Store,
    h: &Horizon,
    inputs: Vec<DecisionInput>,
    open_only: bool,
) -> Result<Vec<(Membership, CheckpointDecision)>, Error> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in inputs {
        if !seen.insert(d.membership_id.clone()) {
            return Err(Error::validation(
                "decisions",
                "one decision per project in a review",
            ));
        }
        let m = store
            .membership(&d.membership_id)?
            .filter(|m| m.deleted_at.is_none() && m.horizon_id == h.id)
            .ok_or_else(|| not_found("membership", &d.membership_id))?;
        if open_only && m.left_on.is_some() {
            return Err(Error::validation(
                "membership_id",
                "the project has left the horizon",
            ));
        }
        let note = crate::guard::note(d.note)?;
        out.push((
            m,
            CheckpointDecision {
                membership_id: d.membership_id,
                decision: d.decision,
                note,
            },
        ));
    }
    Ok(out)
}

/// Saves the review of one due checkpoint of a horizon. Per-project `end`
/// and `replace` close the span (yesterday; on the final day at the final
/// checkpoint). At the final checkpoint the horizon decision is required:
/// `end` ends the horizon on its last day, `renew` also starts a successor
/// the next day with the same name, outcome, interval, blocks and projects.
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
    for (mut m, d) in checked {
        if d.decision.closes() {
            let left = if is_final {
                last_day.max(m.joined_on)
            } else {
                today.pred_opt().unwrap_or(today).max(m.joined_on)
            };
            m.left_on = Some(left);
            m.updated_at = now;
            tx.put_membership(&mut m)?;
            written.memberships.push(m);
        }
        recorded.push(d);
    }
    if let Some(decision) = new.horizon_decision {
        let carried: Vec<Membership> = tx.memberships(&h.id, false)?;
        h.ended_on = Some(last_day);
        h.updated_at = now;
        for mut m in carried.clone() {
            m.left_on = Some(last_day.max(m.joined_on));
            m.updated_at = now;
            tx.put_membership(&mut m)?;
            written.memberships.push(m);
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
            for m in carried {
                let mut span = Membership {
                    id: ids.new_id(),
                    horizon_id: next.id.clone(),
                    joined_on: start,
                    left_on: None,
                    created_at: now,
                    updated_at: now,
                    deleted_at: None,
                    version: 1,
                    ..m
                };
                tx.put_membership(&mut span)?;
                written.memberships.push(span);
            }
            written.horizons.push(next);
        }
    }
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
    Ok(Reviewed {
        review: review_view(tx, r)?,
        written,
    })
}

/// A review edit rewrites only what the review records: spans it closed,
/// the horizon it ended and a successor it created stay (each is edited on
/// its own).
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
    review_view(tx, r)
}

/// Deletes a review (soft delete). Only the record goes: a successor horizon
/// its `renew` created and spans it closed stay. Its checkpoint can be due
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
