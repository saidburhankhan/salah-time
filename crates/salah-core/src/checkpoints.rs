//! Checkpoint reviews: one review decides every due checkpoint of every goal
//! together, with a note and the focus project until the next review.
//! `end`, `replace` and `renew` close the goal's span in the same
//! transaction; `renew` opens the next span, so the goal starts again at goal
//! day 1.
use crate::{
    Store, WriteTx,
    config::Config,
    guard::not_found,
    horizon::{HorizonView, ProjectRef, Settle, due_for, project_ref},
    reports::{Adherence, DayColours, Minutes},
};
use chrono::{DateTime, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    horizon::{
        self, CheckpointDecision, CheckpointReview, Decision, Kind, Membership, OutcomeTest,
        REVIEW_NOTE_MAX,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A recorded decision with its goal's project and the checkpoint's date.
#[derive(Clone, Debug, Serialize)]
pub struct DecisionView {
    pub membership_id: String,
    pub project: ProjectRef,
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
    pub decision: Decision,
    pub note: Option<String>,
}

/// A checkpoint review as clients read it.
#[derive(Clone, Debug, Serialize)]
pub struct ReviewView {
    pub id: String,
    pub horizon_id: String,
    pub day: NaiveDate,
    pub note: Option<String>,
    pub focus_project_id: Option<String>,
    pub focus_project: Option<ProjectRef>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
    pub decisions: Vec<DecisionView>,
}

pub fn review_view(store: &Store, r: CheckpointReview) -> Result<ReviewView, Error> {
    let decisions = r
        .decisions
        .into_iter()
        .map(|d| {
            let m = store
                .membership(&d.membership_id)?
                .ok_or_else(|| not_found("membership", &d.membership_id))?;
            Ok(DecisionView {
                project: project_ref(store, &m.project_id)?,
                date: m.date_of(d.checkpoint)?,
                is_final: m.checkpoints().is_final(d.checkpoint),
                membership_id: d.membership_id,
                checkpoint: d.checkpoint,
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
        id: r.id,
        horizon_id: r.horizon_id,
        day: r.day,
        note: r.note,
        focus_project_id: r.focus_project_id,
        created_at: r.created_at,
        updated_at: r.updated_at,
        deleted_at: r.deleted_at,
        version: r.version,
        decisions,
    })
}

/// `checkpoint.reviews`: the active horizon's reviews, newest first.
pub fn reviews(store: &Store) -> Result<Vec<ReviewView>, Error> {
    store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            return Ok(vec![]);
        };
        store
            .checkpoint_reviews(&h.id)?
            .into_iter()
            .map(|r| review_view(store, r))
            .collect()
    })
}

/// The checkpoint before the one under review.
#[derive(Clone, Debug, Serialize)]
pub struct PreviousCheckpoint {
    pub goal_day: u32,
    pub date: NaiveDate,
    pub decision: Option<String>,
    /// Outcome-test sessions in the window that ended at it.
    pub tests: Vec<OutcomeTest>,
}

/// One goal waiting for its review: the latest due checkpoint, the earlier
/// due ones it passes, the decisions allowed, and the window since the
/// previous checkpoint (goal day 1 at the first): adherence, minutes and
/// outcome-test values, next to the previous window's test values.
#[derive(Clone, Debug, Serialize)]
pub struct PendingGoal {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    pub outcome: Option<String>,
    pub joined_on: NaiveDate,
    pub goal_day: i64,
    pub length_days: Option<u32>,
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Earlier due checkpoints that pass without a decision with this one.
    pub passed: Vec<u32>,
    pub decisions: Vec<Decision>,
    pub previous: Option<PreviousCheckpoint>,
    /// The window: the day after the previous checkpoint (or goal day 1)
    /// through this checkpoint's date.
    pub since: NaiveDate,
    pub adherence: Adherence,
    /// Every session stored on the project in the window (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    pub tests: Vec<OutcomeTest>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LastReview {
    pub id: String,
    pub day: NaiveDate,
}

/// `checkpoint.pending`: everything the checkpoint review page shows.
#[derive(Clone, Debug, Serialize)]
pub struct Pending {
    pub day: NaiveDate,
    /// Some checkpoint is due: the review is offered.
    pub available: bool,
    pub horizon: Option<HorizonView>,
    /// The focus chosen at the last review, until the next one.
    pub focus: Option<ProjectRef>,
    pub last_review: Option<LastReview>,
    pub goals: Vec<PendingGoal>,
}

/// The days from the one after checkpoint `start` (goal day 1 without one)
/// through checkpoint `end`.
fn window(m: &Membership, start: Option<u32>, end: u32) -> Result<(NaiveDate, NaiveDate), Error> {
    let from = match start {
        Some(c) => m.date_of(c + 1)?,
        None => m.joined_on,
    };
    Ok((from, m.date_of(end)?))
}

fn decided(store: &Store, m: &Membership) -> Result<Vec<(u32, String)>, Error> {
    store.checkpoint_decisions(&m.id)
}

pub fn pending(store: &Store, config: &Config, today: NaiveDate) -> Result<Pending, Error> {
    let settle = Settle::new(config, today);
    let mut page = store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            return Ok(Pending {
                day: today,
                available: false,
                horizon: None,
                focus: None,
                last_review: None,
                goals: vec![],
            });
        };
        let last = store.checkpoint_reviews(&h.id)?.into_iter().next();
        let focus = last
            .as_ref()
            .and_then(|r| r.focus_project_id.as_deref())
            .map(|id| project_ref(store, id))
            .transpose()?;
        let mut goals = Vec::new();
        let mut spans = Vec::new();
        for m in store.memberships(&h.id, false)? {
            let done = decided(store, &m)?;
            let due = due_for(store, &m, today)?;
            let Some((&checkpoint, passed)) = due.split_last() else {
                continue;
            };
            let cps = m.checkpoints();
            let before: Vec<u32> = cps.iter().take_while(|c| *c < checkpoint).collect();
            let prev = before.last().copied();
            let (since, date) = window(&m, prev, checkpoint)?;
            let previous = match prev {
                Some(p) => {
                    let (from, to) = window(&m, before.iter().rev().nth(1).copied(), p)?;
                    Some(PreviousCheckpoint {
                        goal_day: p,
                        date: to,
                        decision: done.iter().find(|(c, _)| *c == p).map(|(_, d)| d.clone()),
                        tests: store.outcome_tests(from, to, Some(&m.project_id))?,
                    })
                }
                None => None,
            };
            let is_final = cps.is_final(checkpoint);
            goals.push(PendingGoal {
                membership_id: m.id.clone(),
                project: project_ref(store, &m.project_id)?,
                kind: m.kind,
                outcome: m.outcome.clone(),
                joined_on: m.joined_on,
                goal_day: m.goal_day(today),
                length_days: m.length_days,
                checkpoint,
                date,
                is_final,
                passed: passed.to_vec(),
                decisions: Decision::allowed(is_final).to_vec(),
                previous,
                since,
                adherence: Adherence::default(),
                minutes: 0,
                sessions: 0,
                tests: store.outcome_tests(since, date, Some(&m.project_id))?,
            });
            spans.push(m);
        }
        if let (Some(from), Some(to)) = (
            goals.iter().map(|g| g.since).min(),
            goals.iter().map(|g| g.date).max(),
        ) {
            let colouring = DayColours::load(store, &h, from, to, settle)?;
            for (g, m) in goals.iter_mut().zip(&spans) {
                g.adherence = colouring
                    .project(std::slice::from_ref(m), g.since, g.date)
                    .into();
            }
        }
        goals.sort_by_key(|g| g.date);
        Ok(Pending {
            day: today,
            available: !goals.is_empty(),
            horizon: Some(HorizonView::new(h, today)),
            focus,
            last_review: last.map(|r| LastReview {
                id: r.id,
                day: r.day,
            }),
            goals,
        })
    })?;
    // `stats.table` reads its own snapshot.
    for g in &mut page.goals {
        let minutes = Minutes::load_span(store, config, today, g.since, g.date)?;
        (g.minutes, g.sessions, _) = minutes.of(&g.project.id);
    }
    Ok(page)
}

/// One decision of a review. The `renew_*` fields shape the next span of a
/// renewed goal (default: the same length, kind, outcome and interval).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionInput {
    pub membership_id: String,
    pub checkpoint: u32,
    pub decision: Decision,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub renew_length_days: Option<u32>,
    #[serde(default)]
    pub renew_open: bool,
    #[serde(default)]
    pub renew_kind: Option<Kind>,
    #[serde(default)]
    pub renew_outcome: Option<String>,
    #[serde(default)]
    pub renew_checkpoint_every: Option<u32>,
}

impl DecisionInput {
    fn shapes_renewal(&self) -> bool {
        self.renew_length_days.is_some()
            || self.renew_open
            || self.renew_kind.is_some()
            || self.renew_outcome.is_some()
            || self.renew_checkpoint_every.is_some()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NewReview {
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub focus_project_id: Option<String>,
    pub decisions: Vec<DecisionInput>,
}

/// What a review wrote: the review and the spans it closed or opened.
pub struct Reviewed {
    pub review: ReviewView,
    pub memberships: Vec<Membership>,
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

/// Saves one review with all its decisions. Each decision names a due
/// checkpoint of an open span in the active horizon (one per span) and a
/// decision its checkpoint allows.
pub fn review(
    tx: &WriteTx<'_>,
    new: NewReview,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Reviewed, Error> {
    let h = tx
        .active_horizon()?
        .ok_or_else(|| Error::validation("horizon", "set the horizon first (horizon.set)"))?;
    if new.decisions.is_empty() {
        return Err(Error::validation(
            "decisions",
            "a review decides at least one due checkpoint",
        ));
    }
    let note = review_note(new.note)?;
    if let Some(id) = &new.focus_project_id {
        crate::projects::find(tx, id)?;
    }
    let mut seen = BTreeSet::new();
    let mut checked = Vec::new();
    for d in new.decisions {
        if !seen.insert(d.membership_id.clone()) {
            return Err(Error::validation(
                "decisions",
                "one decision per goal in a review",
            ));
        }
        let m = tx
            .membership(&d.membership_id)?
            .filter(|m| m.deleted_at.is_none() && m.horizon_id == h.id)
            .ok_or_else(|| not_found("membership", &d.membership_id))?;
        if m.left_on.is_some() {
            return Err(Error::validation(
                "membership_id",
                "the goal has left the horizon",
            ));
        }
        if !due_for(tx, &m, today)?.contains(&d.checkpoint) {
            return Err(Error::validation(
                "checkpoint",
                format!(
                    "checkpoint {} of this goal is not due for review",
                    d.checkpoint
                ),
            ));
        }
        let is_final = m.checkpoints().is_final(d.checkpoint);
        if !Decision::allowed(is_final).contains(&d.decision) {
            return Err(Error::validation(
                "decision",
                if is_final {
                    "a final checkpoint is renewed, ended or replaced"
                } else {
                    "an intermediate checkpoint is kept, adjusted, ended or replaced"
                },
            ));
        }
        if d.decision != Decision::Renew && d.shapes_renewal() {
            return Err(Error::validation(
                "renew_length_days",
                "renew_* fields go with a renew decision",
            ));
        }
        let renewal = if d.decision == Decision::Renew {
            Some(renewal(&m, &d)?)
        } else {
            None
        };
        let decision_note = crate::guard::note(d.note.clone())?;
        checked.push((m, d, decision_note, renewal));
    }
    let mut memberships = Vec::new();
    let mut decisions = Vec::new();
    for (mut m, d, decision_note, renewal) in checked {
        if d.decision.closes() {
            // A final checkpoint L closes the goal on its own last day (goal
            // day L, which is due, so never after today): the goal lasts its
            // full length however late the review. An intermediate end or
            // replace closes as `project.leave`: the last day is yesterday
            // (the goal's day 1 at the earliest). A renewed goal starts again
            // the day after.
            let left = if m.checkpoints().is_final(d.checkpoint) {
                m.date_of(d.checkpoint)?
            } else {
                today.pred_opt().unwrap_or(today).max(m.joined_on)
            };
            m.left_on = Some(left);
            m.updated_at = now;
            tx.put_membership(&mut m)?;
            let next = renewal
                .map(|r| {
                    Ok::<_, Error>(Membership {
                        id: ids.new_id(),
                        horizon_id: m.horizon_id.clone(),
                        project_id: m.project_id.clone(),
                        kind: r.kind,
                        outcome: r.outcome,
                        joined_on: left
                            .succ_opt()
                            .ok_or_else(|| Error::validation("day", "date out of range"))?,
                        length_days: r.length_days,
                        checkpoint_every: r.checkpoint_every,
                        left_on: None,
                        position: m.position,
                        created_at: now,
                        updated_at: now,
                        deleted_at: None,
                        version: 1,
                    })
                })
                .transpose()?;
            memberships.push(m);
            if let Some(mut next) = next {
                tx.put_membership(&mut next)?;
                memberships.push(next);
            }
        }
        decisions.push(CheckpointDecision {
            membership_id: d.membership_id,
            checkpoint: d.checkpoint,
            decision: d.decision,
            note: decision_note,
        });
    }
    let mut r = CheckpointReview {
        id: ids.new_id(),
        horizon_id: h.id.clone(),
        day: today,
        note,
        focus_project_id: new.focus_project_id,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
        decisions,
    };
    tx.put_checkpoint_review(&mut r)?;
    Ok(Reviewed {
        review: review_view(tx, r)?,
        memberships,
    })
}

/// The next span of a renewed goal.
struct Renewal {
    kind: Kind,
    outcome: Option<String>,
    length_days: Option<u32>,
    checkpoint_every: u32,
}

fn renewal(m: &Membership, d: &DecisionInput) -> Result<Renewal, Error> {
    if d.renew_open && d.renew_length_days.is_some() {
        return Err(Error::validation(
            "renew_length_days",
            "give a length or open-ended, not both",
        ));
    }
    let length_days = if d.renew_open {
        None
    } else {
        d.renew_length_days.or(m.length_days)
    };
    horizon::validate_length(length_days)?;
    let every = d.renew_checkpoint_every.unwrap_or(m.checkpoint_every);
    if every < crate::horizon::MIN_CHECKPOINT_EVERY {
        return Err(Error::validation(
            "renew_checkpoint_every",
            "checkpoints come every 7 to 36500 goal days",
        ));
    }
    horizon::validate_every(every)?;
    let outcome = match &d.renew_outcome {
        Some(text) if text.trim().is_empty() => None,
        Some(text) => Some(crate::guard::label("renew_outcome", text, 200)?),
        None => m.outcome.clone(),
    };
    Ok(Renewal {
        kind: d.renew_kind.unwrap_or(m.kind),
        outcome,
        length_days,
        checkpoint_every: every,
    })
}
