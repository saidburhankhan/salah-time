//! Horizons: many user-created long-term goals, each with its own Day N,
//! length (or open-ended), computed checkpoints and blocks; projects attach to
//! them. Plus the day colour and streak read from day-goal states.
use crate::error::Error;
use crate::goal::State;
use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// Longest horizon length: 100 years.
pub const MAX_LENGTH_DAYS: u32 = 36_500;
/// Default checkpoint interval in horizon days.
pub const DEFAULT_CHECKPOINT_EVERY: u32 = 100;
/// The shortest checkpoint interval: a week.
pub const MIN_CHECKPOINT_EVERY: u32 = 7;
pub const DEFAULT_BLOCK_DAYS: u32 = 100;
pub const BLOCK_DAYS: std::ops::RangeInclusive<u32> = 7..=365;
pub const NAME_MAX: usize = 80;
pub const OUTCOME_MAX: usize = 200;

/// A horizon: name, Day 1, length (`None`: open-ended), checkpoint interval,
/// block length and optional outcome. Several run at the same time.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Horizon {
    pub id: String,
    pub name: String,
    pub start_day: NaiveDate,
    pub length_days: Option<u32>,
    pub checkpoint_every: u32,
    pub block_days: u32,
    pub outcome: Option<String>,
    pub position: i64,
    pub ended_on: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl Horizon {
    pub fn validate_block_days(block_days: u32) -> Result<(), Error> {
        if BLOCK_DAYS.contains(&block_days) {
            Ok(())
        } else {
            Err(Error::validation("block_days", "a block has 7 to 365 days"))
        }
    }

    /// Day N of `day` (Day 1 = `start_day`); 0 or less before the start.
    pub fn day_number(&self, day: NaiveDate) -> i64 {
        (day - self.start_day).num_days() + 1
    }

    /// The block size in use: `block_days`, or the length when a fixed
    /// horizon is shorter than its block (its block covers its whole length).
    pub fn effective_block_days(&self) -> u32 {
        self.length_days
            .map_or(self.block_days, |l| self.block_days.min(l.max(1)))
    }

    /// The 1-based block containing `day`, or `None` before Day 1.
    pub fn block(&self, day: NaiveDate) -> Option<i64> {
        let n = self.day_number(day);
        (n >= 1).then(|| (n - 1) / i64::from(self.effective_block_days()) + 1)
    }

    /// Days until Day 1, when it is still ahead.
    pub fn starts_in(&self, day: NaiveDate) -> Option<i64> {
        let n = self.day_number(day);
        (n < 1).then_some(1 - n)
    }

    /// Whether the horizon runs on `day`: live, begun and not ended.
    pub fn runs(&self, day: NaiveDate) -> bool {
        self.deleted_at.is_none()
            && self.start_day <= day
            && self.ended_on.is_none_or(|end| day <= end)
    }

    pub fn checkpoints(&self) -> Checkpoints {
        Checkpoints {
            length: self.length_days,
            every: self.checkpoint_every,
        }
    }

    /// The calendar day of Day `n`.
    pub fn date_of(&self, n: u32) -> Result<NaiveDate, Error> {
        date_of(self.start_day, n)
    }

    /// The day of Day L for a fixed length.
    pub fn last_day(&self) -> Result<Option<NaiveDate>, Error> {
        self.length_days.map(|l| self.date_of(l)).transpose()
    }
}

/// How a project takes part in the horizon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Growth,
    Maintenance,
    Process,
    Limit,
}

/// One span of a project attached to a horizon, from `joined_on` through
/// `left_on` (inclusive) or open. Its days count only while the horizon runs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Membership {
    pub id: String,
    pub horizon_id: String,
    pub project_id: String,
    pub kind: Kind,
    pub joined_on: NaiveDate,
    pub left_on: Option<NaiveDate>,
    pub position: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl Membership {
    /// Whether `day` lies inside this span (the horizon's running days are
    /// checked separately).
    pub fn covers(&self, day: NaiveDate) -> bool {
        self.deleted_at.is_none()
            && self.joined_on <= day
            && self.left_on.is_none_or(|left| day <= left)
    }
}

/// Day n of `day` for a count whose day 1 is `joined_on`.
pub fn goal_day(joined_on: NaiveDate, day: NaiveDate) -> i64 {
    (day - joined_on).num_days() + 1
}

/// The calendar day of goal day `n` (n ≥ 1).
pub fn date_of(joined_on: NaiveDate, n: u32) -> Result<NaiveDate, Error> {
    joined_on
        .checked_add_days(Days::new(u64::from(n.max(1) - 1)))
        .ok_or_else(|| Error::validation("length_days", "checkpoint falls outside dates"))
}

pub fn validate_length(length: Option<u32>) -> Result<(), Error> {
    match length {
        Some(l) if !(1..=MAX_LENGTH_DAYS).contains(&l) => Err(Error::validation(
            "length_days",
            "a horizon lasts 1 to 36500 days, or is open-ended",
        )),
        _ => Ok(()),
    }
}

pub fn validate_every(every: u32) -> Result<(), Error> {
    if (MIN_CHECKPOINT_EVERY..=MAX_LENGTH_DAYS).contains(&every) {
        Ok(())
    } else {
        Err(Error::validation(
            "checkpoint_every",
            "checkpoints come every 7 to 36500 days",
        ))
    }
}

/// A horizon's checkpoints in horizon days, computed from its length `L` and
/// interval `I`: every multiple of `I` below `L` (all multiples when
/// open-ended) plus `L`; when `L ≤ I`, halfway `ceil(L / 2)` and `L`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoints {
    pub length: Option<u32>,
    pub every: u32,
}

impl Checkpoints {
    /// Checkpoints in order; endless for an open-ended goal.
    pub fn iter(self) -> impl Iterator<Item = u32> {
        let every = self.every.max(1);
        let length = self.length;
        let short = length.filter(|l| *l <= every);
        let halfway = short.map(|l| l.div_ceil(2)).filter(|h| Some(*h) != short);
        let multiples = (1u32..)
            .map_while(move |k| k.checked_mul(every))
            .take_while(move |c| short.is_none() && length.is_none_or(|l| *c < l));
        halfway.into_iter().chain(multiples).chain(length)
    }

    /// The final checkpoint: the length, when fixed.
    pub fn is_final(self, c: u32) -> bool {
        self.length == Some(c)
    }

    /// The first checkpoint on or after goal day `n`.
    pub fn next_from(self, n: i64) -> Option<u32> {
        let n = n.max(1);
        self.iter().find(|c| i64::from(*c) >= n)
    }

    /// Every checkpoint up to goal day `n`.
    pub fn through(self, n: i64) -> impl Iterator<Item = u32> {
        self.iter().take_while(move |c| i64::from(*c) <= n)
    }
}

/// What a checkpoint review decided for one attached project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Keep,
    Adjust,
    End,
    Replace,
}

impl Decision {
    /// `end` and `replace` close the project's span.
    pub fn closes(self) -> bool {
        matches!(self, Decision::End | Decision::Replace)
    }
}

/// What the final checkpoint decides for the horizon itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HorizonDecision {
    /// A successor horizon starts the day after the final day.
    Renew,
    End,
}

/// The longest note on a checkpoint review.
pub const REVIEW_NOTE_MAX: usize = 5000;

/// One project's decision in a review.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CheckpointDecision {
    pub membership_id: String,
    pub decision: Decision,
    pub note: Option<String>,
}

/// One review of one horizon checkpoint (horizon day number): a decision per
/// listed project, the horizon decision at the final checkpoint, a note and
/// the focus project until the next review.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CheckpointReview {
    pub id: String,
    pub horizon_id: String,
    pub checkpoint: u32,
    /// The day the review was held.
    pub day: NaiveDate,
    pub note: Option<String>,
    pub focus_project_id: Option<String>,
    pub horizon_decision: Option<HorizonDecision>,
    /// The successor's length chosen with `renew` (`None`: open-ended).
    pub renew_length_days: Option<u32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
    pub decisions: Vec<CheckpointDecision>,
}

/// One metric value of an outcome-test session.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TestValue {
    pub metric_id: String,
    pub name: String,
    pub unit: String,
    pub value: f64,
}

/// A finished session on a task marked `outcome_test`, with its metric values
/// (the test results) and the project stored on the session.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OutcomeTest {
    pub day: NaiveDate,
    pub session_id: String,
    pub item_id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub minutes: Option<i64>,
    pub values: Vec<TestValue>,
}

/// A day's colour: the worst state over its scoring day goals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Colour {
    Red,
    Yellow,
    Green,
}

/// The colour of a day from the states of its day goals, and whether any of
/// them is `over` (green with a flag). `none` and `paused` are neutral; no
/// scoring goal means no colour.
pub fn day_colour(states: impl IntoIterator<Item = State>) -> (Option<Colour>, bool) {
    let mut colour = None;
    let mut over = false;
    for state in states {
        let c = match state {
            State::Red => Colour::Red,
            State::Yellow => Colour::Yellow,
            State::Green => Colour::Green,
            State::Over => {
                over = true;
                Colour::Green
            }
            State::None | State::Paused => continue,
        };
        colour = Some(colour.map_or(c, |w: Colour| w.min(c)));
    }
    (colour, over)
}

/// Consecutive closed non-red days back from the day before `today`
/// (`closed` colours, newest first, already limited to running days). Today
/// adds one once it is not red; it never breaks the streak before it ends.
pub fn streak(today: Option<Colour>, closed: impl IntoIterator<Item = Option<Colour>>) -> u32 {
    let mut count = 0;
    for colour in closed {
        if colour == Some(Colour::Red) {
            break;
        }
        count += 1;
    }
    if today != Some(Colour::Red) {
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn dates(length: Option<u32>, every: u32, take: usize) -> Vec<String> {
        let joined = d("2027-01-01");
        Checkpoints { length, every }
            .iter()
            .take(take)
            .map(|c| date_of(joined, c).unwrap().to_string())
            .collect()
    }

    #[test]
    fn checkpoints_follow_the_one_rule_for_every_length() {
        let list = |length, every| {
            Checkpoints { length, every }
                .iter()
                .take(50)
                .collect::<Vec<_>>()
        };
        assert_eq!(list(Some(40), 100), [20, 40]);
        assert_eq!(list(Some(100), 100), [50, 100]);
        assert_eq!(list(Some(101), 100), [100, 101]);
        assert_eq!(list(Some(250), 100), [100, 200, 250]);
        assert_eq!(list(Some(200), 100), [100, 200]);
        assert_eq!(list(Some(1), 100), [1]);
        assert_eq!(list(Some(3), 100), [2, 3]);
        assert_eq!(list(Some(1000), 100).len(), 10);
        assert_eq!(list(None, 100)[..3], [100, 200, 300]);
        assert_eq!(list(None, 100).len(), 50);
        assert_eq!(list(Some(90), 30), [30, 60, 90]);
        let ten_years = list(Some(3650), 100);
        assert_eq!(ten_years.len(), 37);
        assert_eq!(ten_years[35..], [3600, 3650]);
    }

    #[test]
    fn acceptance_dates_for_goals_joined_on_2027_01_01() {
        assert_eq!(dates(Some(40), 100, 10), ["2027-01-20", "2027-02-09"]);
        assert_eq!(
            dates(Some(250), 100, 10),
            ["2027-04-10", "2027-07-19", "2027-09-07"]
        );
        let thousand = dates(Some(1000), 100, 20);
        assert_eq!(thousand.len(), 10);
        assert_eq!(thousand[..2], ["2027-04-10", "2027-07-19"]);
        assert_eq!(thousand[9], "2029-09-26");
        let joined = d("2027-01-01");
        for (k, date) in thousand.iter().enumerate() {
            let n = 100 * (k as i64 + 1);
            assert_eq!(goal_day(joined, d(date)), n);
        }
        let ten = dates(Some(3650), 100, 40);
        assert_eq!(ten.len(), 37);
        assert_eq!(ten[35], "2036-11-08");
        assert_eq!(ten[36], "2036-12-28");
        let open = dates(None, 100, 3);
        assert_eq!(open, ["2027-04-10", "2027-07-19", "2027-10-27"]);
        let c = Checkpoints {
            length: None,
            every: 100,
        };
        assert!(!c.iter().take(1000).any(|x| c.is_final(x)));
    }

    #[test]
    fn next_and_due_checkpoints_count_from_goal_days() {
        let c = Checkpoints {
            length: Some(250),
            every: 100,
        };
        assert_eq!(c.next_from(-5), Some(100));
        assert_eq!(c.next_from(100), Some(100));
        assert_eq!(c.next_from(101), Some(200));
        assert_eq!(c.next_from(250), Some(250));
        assert_eq!(c.next_from(251), None);
        assert_eq!(c.through(220).collect::<Vec<_>>(), [100, 200]);
        assert!(c.is_final(250) && !c.is_final(200));
        let open = Checkpoints {
            length: None,
            every: 100,
        };
        assert_eq!(open.next_from(1001), Some(1100));
        assert_eq!(open.through(250).collect::<Vec<_>>(), [100, 200]);
    }

    #[test]
    fn horizon_days_and_blocks_from_2027_01_01() {
        let h = Horizon {
            id: "h".into(),
            name: "Quran 1000".into(),
            start_day: d("2027-01-01"),
            length_days: Some(1000),
            checkpoint_every: 100,
            block_days: 100,
            outcome: None,
            position: 0,
            ended_on: None,
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
            deleted_at: None,
            version: 1,
        };
        assert_eq!(h.day_number(d("2027-01-01")), 1);
        assert_eq!(h.day_number(d("2027-04-10")), 100);
        assert_eq!(h.day_number(d("2027-09-07")), 250);
        assert_eq!(h.day_number(d("2028-05-14")), 500);
        assert_eq!(h.day_number(d("2029-01-19")), 750);
        assert_eq!(h.day_number(d("2029-09-26")), 1000);
        assert_eq!(h.block(d("2027-04-10")), Some(1));
        assert_eq!(h.block(d("2027-04-11")), Some(2));
        assert_eq!(h.block(d("2026-12-31")), None);
        assert_eq!(h.starts_in(d("2026-12-02")), Some(30));
        assert_eq!(h.starts_in(d("2027-01-01")), None);
        assert_eq!(h.last_day().unwrap(), Some(d("2029-09-26")));
        assert!(h.runs(d("2027-01-01")) && !h.runs(d("2026-12-31")));
        let ended = Horizon {
            ended_on: Some(d("2027-02-01")),
            ..h.clone()
        };
        assert!(ended.runs(d("2027-02-01")) && !ended.runs(d("2027-02-02")));
        let career = Horizon {
            start_day: d("2027-01-15"),
            length_days: Some(40),
            ..h.clone()
        };
        let dates: Vec<_> = career
            .checkpoints()
            .iter()
            .map(|c| career.date_of(c).unwrap().to_string())
            .collect();
        assert_eq!(dates, ["2027-02-03", "2027-02-23"]);
        assert_eq!(career.effective_block_days(), 40);
        assert_eq!(career.block(d("2027-02-23")), Some(1));
        assert_eq!(h.effective_block_days(), 100);
        let open = Horizon {
            length_days: None,
            ..h.clone()
        };
        assert_eq!(open.effective_block_days(), 100);
        let week = Horizon { block_days: 7, ..h };
        assert_eq!(week.block(d("2027-01-08")), Some(2));
        assert!(Horizon::validate_block_days(6).is_err());
        assert!(Horizon::validate_block_days(365).is_ok());
    }

    #[test]
    fn day_colour_is_the_worst_state_and_over_is_green_with_a_flag() {
        use State::*;
        assert_eq!(day_colour([]), (Option::None, false));
        assert_eq!(day_colour([Paused, None]), (Option::None, false));
        assert_eq!(day_colour([Green, Over]), (Some(Colour::Green), true));
        assert_eq!(day_colour([Over, Yellow]), (Some(Colour::Yellow), true));
        assert_eq!(day_colour([Green, Red, Yellow]), (Some(Colour::Red), false));
    }

    #[test]
    fn red_breaks_the_streak_and_today_never_breaks_it() {
        let (r, y, g) = (Some(Colour::Red), Some(Colour::Yellow), Some(Colour::Green));
        assert_eq!(streak(r, [g, y, r, g]), 2);
        assert_eq!(streak(g, [g, None, g]), 4);
        assert_eq!(streak(y, []), 1);
    }
}
