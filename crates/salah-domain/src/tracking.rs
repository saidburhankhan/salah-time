//! Day-centred tracking entities shared by storage, core, and protocol.

use crate::day::{BlockKey, BoundaryId};
use crate::item::{self, Repeat, Weekdays};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub color: String,
    pub note: Option<String>,
    pub archived: bool,
    /// Whether the project's sessions count toward the all-work totals
    /// (stats, review, insights, reports). Goals never read it: it only
    /// prefills a new all-work goal's exclude list, which is then the goal's own.
    #[serde(default = "default_true")]
    pub in_all_work: bool,
    #[serde(default)]
    pub tag_ids: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[serde(default = "default_version")]
    pub version: i64,
}

#[derive(Debug, Serialize)]
pub struct PausePreview {
    pub goals: i64,
    pub routines: i64,
    pub open_tasks: i64,
}

/// The colour-coded project a row belongs to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    pub color: String,
}

impl From<&Project> for ProjectRef {
    fn from(project: &Project) -> Self {
        Self {
            id: project.id.clone(),
            name: project.name.clone(),
            color: project.color.clone(),
        }
    }
}

/// Task label returned alongside historical work.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemRef {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[serde(default = "default_version")]
    pub version: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetricKind {
    Count,
    Scale,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rollup {
    Sum,
    Avg,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub kind: MetricKind,
    pub scale_max: Option<i64>,
    pub rollup: Rollup,
    pub builtin: bool,
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[serde(default = "default_version")]
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMetric {
    pub project_id: String,
    pub metric_id: String,
    /// Stored for protocol compatibility. All metric values are optional.
    pub required: bool,
    pub position: i64,
}

/// A reusable plan line. `day` is its first/applicable day (the v1
/// `start_day` column); concrete historical plans are represented by
/// [`DayPlanLine`]. A one-time item without a block and day is in the
/// backlog: it is in no day's plan until it is scheduled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub epic_id: Option<String>,
    /// Inherit from the project when absent. An empty list asks for nothing.
    #[serde(default)]
    pub metric_ids: Option<Vec<String>>,
    pub block: Option<BoundaryId>,
    pub repeat: Repeat,
    #[serde(default)]
    pub weekdays: Option<Weekdays>,
    pub day: Option<NaiveDate>,
    /// Inclusive final tracking day of a routine. Older history has no end.
    #[serde(default)]
    pub end_day: Option<NaiveDate>,
    pub planned_minutes: Option<i64>,
    /// A one-time task with a project whose sessions' values are outcome tests.
    #[serde(default)]
    pub outcome_test: bool,
    #[serde(default)]
    pub position: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[serde(default = "default_version")]
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub item_id: Option<String>,
    pub project_id: Option<String>,
    pub epic_id: Option<String>,
    pub block: BlockKey,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub minutes: Option<i64>,
    pub note: Option<String>,
    #[serde(default)]
    pub values: Vec<SessionValue>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[serde(default = "default_version")]
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionValue {
    pub metric_id: String,
    pub value: f64,
}

/// The visible fields of one timestamped note on a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SessionNote {
    pub id: String,
    pub at: DateTime<Utc>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DayBlockSource {
    Official,
    Calculated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayBlock {
    pub day: NaiveDate,
    pub block: BoundaryId,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub source: DayBlockSource,
}

/// Clock data needed to display a frozen day in its original local time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayClock {
    pub offset_seconds: i32,
    pub sunrise_minutes: Option<i64>,
    pub sleep_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayPlanLine {
    pub day: NaiveDate,
    pub block: BoundaryId,
    pub item_id: String,
    /// The item's project when the line was planned.
    pub project_id: Option<String>,
    pub epic_id: Option<String>,
    pub planned_minutes: Option<i64>,
}

pub fn default_version() -> i64 {
    1
}

const fn default_true() -> bool {
    true
}

impl Metric {
    pub fn validate_value(&self, value: f64) -> Result<(), String> {
        if self.archived {
            return Err(format!("metric {:?} is archived", self.id));
        }
        let valid = match self.kind {
            MetricKind::Count => value >= 0.0 && value.is_finite(),
            MetricKind::Scale => {
                value.fract() == 0.0
                    && value >= 1.0
                    && self.scale_max.is_some_and(|max| value <= max as f64)
            }
            MetricKind::Check => value == 0.0 || value == 1.0,
        };
        if valid {
            Ok(())
        } else {
            Err(format!("invalid value for metric {:?}", self.id))
        }
    }
}

impl Item {
    pub fn is_live(&self) -> bool {
        self.deleted_at.is_none()
    }

    pub fn ended(&self, today: NaiveDate) -> bool {
        self.end_day.is_some_and(|end| end < today)
    }

    /// A one-time item with no day and block, planned on no day.
    pub fn is_backlog(&self) -> bool {
        self.block.is_none()
    }

    pub fn applies_to(&self, day: NaiveDate) -> bool {
        self.is_live() && self.recurs_on(day)
    }

    /// Whether the repeat rule falls on `day`, whatever the item's liveness.
    /// A backlog item recurs on no day.
    pub fn recurs_on(&self, day: NaiveDate) -> bool {
        use chrono::Datelike;
        let Some(first) = self.day.filter(|_| self.block.is_some()) else {
            return false;
        };
        if self.ended(day) {
            return false;
        }
        match self.repeat {
            Repeat::None => first == day,
            Repeat::Daily => first <= day,
            Repeat::Weekly => {
                first <= day
                    && self
                        .weekdays
                        .is_some_and(|days| days.contains(day.weekday()))
            }
        }
    }

    /// First date on or after `from` (and the item's first day) on which it applies.
    pub fn next_occurrence(&self, from: NaiveDate) -> Option<NaiveDate> {
        let first = self.day.filter(|_| self.block.is_some())?;
        if self.repeat == Repeat::None && first < from {
            return None;
        }
        item::next_occurrence(self.repeat, self.weekdays, first.max(from))
            .filter(|date| !self.ended(*date))
    }

    pub fn schedule_text(&self) -> String {
        item::schedule_text(self.repeat, self.weekdays)
    }
}

impl Session {
    pub fn is_live(&self) -> bool {
        self.deleted_at.is_none()
    }

    pub fn is_running(&self) -> bool {
        self.is_live() && self.started_at.is_some() && self.ended_at.is_none()
    }

    /// A live completion tick has neither logged minutes nor a running timer.
    pub fn is_tick(&self) -> bool {
        self.is_live() && self.minutes.is_none() && !self.is_running()
    }

    /// Weight of this session in an `avg` rollup: its minutes, a tick weighs 1.
    pub fn weight(&self) -> f64 {
        self.minutes.unwrap_or(1).max(1) as f64
    }

    pub fn value(&self, metric_id: &str) -> Option<f64> {
        self.values
            .iter()
            .find(|v| v.metric_id == metric_id)
            .map(|v| v.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(kind: MetricKind, scale_max: Option<i64>) -> Metric {
        let now = Utc::now();
        Metric {
            id: "metric".into(),
            name: "Metric".into(),
            unit: String::new(),
            kind,
            scale_max,
            rollup: Rollup::Avg,
            builtin: false,
            archived: false,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            version: 1,
        }
    }

    fn item(repeat: Repeat, weekdays: Option<Weekdays>) -> Item {
        let now = Utc::now();
        Item {
            id: "item".into(),
            title: "Item".into(),
            project_id: None,
            epic_id: None,
            metric_ids: None,
            block: Some(BoundaryId::Fajr),
            repeat,
            weekdays,
            day: Some(day(20)),
            end_day: None,
            planned_minutes: None,
            outcome_test: false,
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            version: 1,
        }
    }

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, day).unwrap()
    }

    #[test]
    fn items_apply_by_repeat_rule_from_their_first_day() {
        let once = item(Repeat::None, None);
        assert!(once.applies_to(day(20)) && !once.applies_to(day(21)));
        assert_eq!(once.next_occurrence(day(19)), Some(day(20)));
        assert_eq!(once.next_occurrence(day(21)), None);
        let daily = item(Repeat::Daily, None);
        assert!(daily.applies_to(day(25)) && !daily.applies_to(day(19)));
        // 2026-11-23 is a Monday.
        let weekly = item(Repeat::Weekly, Some(Weekdays::parse_list("mon").unwrap()));
        assert!(weekly.applies_to(day(23)) && !weekly.applies_to(day(24)));
        assert_eq!(weekly.next_occurrence(day(1)), Some(day(23)));
        let mut ending = weekly.clone();
        ending.end_day = Some(day(24));
        assert_eq!(ending.next_occurrence(day(23)), Some(day(23)));
        assert_eq!(ending.next_occurrence(day(24)), None);
        assert!(!ending.applies_to(day(30)));
        let mut removed = daily.clone();
        removed.deleted_at = Some(Utc::now());
        assert!(!removed.applies_to(day(25)));
        let mut backlog = once.clone();
        (backlog.block, backlog.day) = (None, None);
        assert!(backlog.is_backlog() && !backlog.applies_to(day(20)));
        assert_eq!(backlog.next_occurrence(day(1)), None);
    }

    #[test]
    fn item_history_written_before_the_backlog_still_decodes() {
        let json = r#"{"id":"i","title":"Read","project_id":null,"block":"fajr",
            "repeat":"daily","day":"2026-11-20","planned_minutes":20,
            "created_at":"2026-11-20T04:00:00Z","updated_at":"2026-11-20T04:00:00Z",
            "deleted_at":null}"#;
        let old: Item = serde_json::from_str(json).unwrap();
        assert_eq!(
            (old.block, old.day),
            (Some(BoundaryId::Fajr), Some(day(20)))
        );
        assert_eq!((old.epic_id.as_deref(), old.version), (None, 1));
        let mut backlog = old.clone();
        (backlog.block, backlog.day, backlog.repeat) = (None, None, Repeat::None);
        let round: Item = serde_json::from_str(&serde_json::to_string(&backlog).unwrap()).unwrap();
        assert_eq!(round, backlog);
    }

    #[test]
    fn running_sessions_have_a_start_and_no_end() {
        let now = Utc::now();
        let mut session = Session {
            id: "s".into(),
            item_id: None,
            project_id: Some("p".into()),
            epic_id: None,
            block: BlockKey {
                day: day(20),
                start: BoundaryId::Fajr,
            },
            started_at: Some(now),
            ended_at: None,
            minutes: None,
            note: None,
            values: vec![],
            created_at: now,
            updated_at: now,
            deleted_at: None,
            version: 1,
        };
        assert!(session.is_running());
        session.ended_at = Some(now);
        assert!(!session.is_running());
    }

    #[test]
    fn metric_values_follow_the_locked_rules() {
        assert!(metric(MetricKind::Count, None).validate_value(0.5).is_ok());
        assert!(
            metric(MetricKind::Count, None)
                .validate_value(-1.0)
                .is_err()
        );
        assert!(
            metric(MetricKind::Scale, Some(5))
                .validate_value(5.0)
                .is_ok()
        );
        assert!(
            metric(MetricKind::Scale, Some(5))
                .validate_value(2.5)
                .is_err()
        );
        assert!(metric(MetricKind::Check, None).validate_value(1.0).is_ok());
        assert!(metric(MetricKind::Check, None).validate_value(2.0).is_err());
    }
}
