//! Period goals with tiered standards and their read-time states.
use crate::error::Error;
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// A goal's period: the tracking day (Sleep boundary), a Monday-first week or a
/// calendar month.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Week,
    Month,
}

impl Period {
    /// The first and last day of the period containing `day`.
    pub fn bounds(self, day: NaiveDate) -> Result<(NaiveDate, NaiveDate), Error> {
        let (from, to) = match self {
            Self::Day => (Some(day), Some(day)),
            Self::Week => {
                let offset = u64::from(day.weekday().num_days_from_monday());
                (
                    day.checked_sub_days(Days::new(offset)),
                    day.checked_add_days(Days::new(6 - offset)),
                )
            }
            Self::Month => {
                let from = day.with_day(1);
                let to = from
                    .and_then(|d| d.checked_add_months(Months::new(1)))
                    .and_then(|d| d.pred_opt());
                (from, to)
            }
        };
        let (from, to) = (from.ok_or_else(date_error)?, to.ok_or_else(date_error)?);
        if !(0..=9999).contains(&from.year()) || !(0..=9999).contains(&to.year()) {
            return Err(date_error());
        }
        Ok((from, to))
    }
}

fn date_error() -> Error {
    Error::validation("date", "period falls outside YYYY-MM-DD dates")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    AtLeast,
    AtMost,
}

/// At most one id is set; none means all work.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub project_id: Option<String>,
    pub epic_id: Option<String>,
    pub item_id: Option<String>,
}

/// The standards in force from `from_day` (the first day of a period) until the
/// next tier row. `at_least`: floor ≤ target ≤ ceiling. `at_most`: no floor,
/// `target` is the green limit and `ceiling` the yellow limit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Tier {
    pub from_day: NaiveDate,
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
}

impl Tier {
    pub fn validate(&self, direction: Direction) -> Result<(), Error> {
        if !self.target.is_finite() || self.target <= 0.0 {
            return Err(Error::validation(
                "target",
                "target must be finite and positive",
            ));
        }
        if let Some(floor) = self.floor {
            if direction == Direction::AtMost {
                return Err(Error::validation(
                    "floor",
                    "an at_most goal has no floor; use target and ceiling",
                ));
            }
            if !floor.is_finite() || floor < 0.0 || floor > self.target {
                return Err(Error::validation(
                    "floor",
                    "floor must be finite, at least 0 and at most the target",
                ));
            }
        }
        if let Some(ceiling) = self.ceiling
            && (!ceiling.is_finite() || ceiling < self.target)
        {
            return Err(Error::validation(
                "ceiling",
                "ceiling must be finite and at least the target",
            ));
        }
        Ok(())
    }

    /// The period's state from a comparison of its value with each threshold
    /// (`None` when the period has no value).
    pub fn state(&self, direction: Direction, cmp: impl Fn(f64) -> Option<Ordering>) -> State {
        let Some(to_target) = cmp(self.target) else {
            return State::None;
        };
        let above = |limit: Option<f64>| limit.and_then(&cmp).is_some_and(Ordering::is_gt);
        match direction {
            Direction::AtLeast => {
                if to_target.is_lt() {
                    match self.floor {
                        Some(floor) if cmp(floor).is_some_and(Ordering::is_ge) => State::Yellow,
                        _ => State::Red,
                    }
                } else if above(self.ceiling) {
                    State::Over
                } else {
                    State::Green
                }
            }
            Direction::AtMost => {
                if to_target.is_le() {
                    State::Green
                } else if self.ceiling.is_some() && !above(self.ceiling) {
                    State::Yellow
                } else {
                    State::Red
                }
            }
        }
    }
}

/// The tier in force for the period starting on `first`: the latest row whose
/// `from_day` is on or before it (else the earliest row).
pub fn tier_for(tiers: &[Tier], first: NaiveDate) -> Option<&Tier> {
    tiers
        .iter()
        .rev()
        .find(|t| t.from_day <= first)
        .or_else(|| tiers.first())
}

/// A period's computed state. `none`: a metric goal without a value;
/// `paused`: the scope's project is paused in the period, or every day of
/// the period is excused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Red,
    Yellow,
    Green,
    Over,
    None,
    Paused,
}

impl State {
    /// Green or over: the standard was reached.
    pub fn reached(self) -> bool {
        matches!(self, Self::Green | Self::Over)
    }
}

/// A goal identity. Its standards live in `tiers` (oldest first), so a tier
/// edit keeps past periods scored with the tiers they had.
#[derive(Clone, Debug, Serialize)]
pub struct Goal {
    pub id: String,
    #[serde(flatten)]
    pub scope: Scope,
    pub period: Period,
    pub metric_id: Option<String>,
    pub direction: Direction,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub position: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub version: i64,
    #[serde(skip)]
    pub tiers: Vec<Tier>,
}

/// One period's value computed from sessions; `value` is `None` for a metric
/// no session in the period recorded.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub value: Option<f64>,
    pub state: State,
    /// Present when the period's sum exceeds the finite numeric range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PauseProject {
    pub id: String,
    pub name: String,
}

pub struct GoalPause {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub project: PauseProject,
}

/// A goal with the tier and progress of the period containing the requested day.
#[derive(Clone, Debug, Serialize)]
pub struct GoalView {
    pub paused: bool,
    pub paused_project: Option<PauseProject>,
    /// Excused days in the period: a day goal's excused day reads `paused`;
    /// a week or month goal's tiers scale by the non-excused share.
    pub excused_days: u32,
    #[serde(flatten)]
    pub goal: Goal,
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
    pub scope_label: Option<String>,
    pub progress: Progress,
}

/// One period of `goals.history` with the tier it was scored with.
#[derive(Clone, Debug, Serialize)]
pub struct HistoryRow {
    #[serde(skip)]
    pub paused_project: Option<PauseProject>,
    /// Excused days in the period (the tiers are already scaled).
    pub excused_days: u32,
    #[serde(flatten)]
    pub progress: Progress,
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn weeks_run_monday_to_sunday_days_are_one_day_and_months_are_calendar_months() {
        let week = |day| Period::Week.bounds(d(day)).unwrap();
        assert_eq!(week("2031-05-18"), (d("2031-05-12"), d("2031-05-18")));
        assert_eq!(week("2031-05-19"), (d("2031-05-19"), d("2031-05-25")));
        assert_eq!(week("2031-05-21"), (d("2031-05-19"), d("2031-05-25")));
        let day = Period::Day.bounds(d("2031-05-18")).unwrap();
        assert_eq!(day, (d("2031-05-18"), d("2031-05-18")));
        assert!(Period::Week.bounds(d("9999-12-31")).is_err());
        let month = |day| Period::Month.bounds(d(day)).unwrap();
        assert_eq!(month("2032-02-15"), (d("2032-02-01"), d("2032-02-29")));
        assert_eq!(month("2031-12-31"), (d("2031-12-01"), d("2031-12-31")));
        assert_eq!(month("9999-12-31"), (d("9999-12-01"), d("9999-12-31")));
    }

    fn tier(floor: Option<f64>, target: f64, ceiling: Option<f64>) -> Tier {
        Tier {
            from_day: d("2027-01-01"),
            floor,
            target,
            ceiling,
        }
    }

    fn state(t: &Tier, direction: Direction, value: f64) -> State {
        t.state(direction, |x| value.partial_cmp(&x))
    }

    #[test]
    fn at_least_and_at_most_tiers_map_values_to_states() {
        let quran = tier(Some(15.), 60., Some(150.));
        for (value, expected) in [
            (10., State::Red),
            (15., State::Yellow),
            (30., State::Yellow),
            (60., State::Green),
            (150., State::Green),
            (160., State::Over),
        ] {
            assert_eq!(
                state(&quran, Direction::AtLeast, value),
                expected,
                "{value}"
            );
        }
        let career = tier(Some(0.), 60., None);
        assert_eq!(state(&career, Direction::AtLeast, 0.), State::Yellow);
        assert_eq!(state(&career, Direction::AtLeast, 900.), State::Green);
        let bare = tier(None, 60., None);
        assert_eq!(state(&bare, Direction::AtLeast, 59.), State::Red);
        let limit = tier(None, 30., Some(60.));
        for (value, expected) in [
            (20., State::Green),
            (30., State::Green),
            (45., State::Yellow),
            (60., State::Yellow),
            (70., State::Red),
        ] {
            assert_eq!(state(&limit, Direction::AtMost, value), expected, "{value}");
        }
        assert_eq!(
            state(&tier(None, 30., None), Direction::AtMost, 31.),
            State::Red
        );
        assert_eq!(bare.state(Direction::AtLeast, |_| None), State::None);
    }

    #[test]
    fn tiers_validate_floor_and_ceiling_against_the_direction() {
        assert!(
            tier(Some(0.), 60., None)
                .validate(Direction::AtLeast)
                .is_ok()
        );
        assert!(
            tier(Some(61.), 60., None)
                .validate(Direction::AtLeast)
                .is_err()
        );
        assert!(
            tier(Some(-1.), 60., None)
                .validate(Direction::AtLeast)
                .is_err()
        );
        assert!(
            tier(None, 60., Some(59.))
                .validate(Direction::AtLeast)
                .is_err()
        );
        assert!(tier(None, 0., None).validate(Direction::AtLeast).is_err());
        assert!(
            tier(Some(1.), 30., Some(60.))
                .validate(Direction::AtMost)
                .is_err()
        );
        assert!(
            tier(None, 30., Some(60.))
                .validate(Direction::AtMost)
                .is_ok()
        );
        assert!(
            tier(None, f64::INFINITY, None)
                .validate(Direction::AtMost)
                .is_err()
        );
    }

    #[test]
    fn a_period_uses_the_latest_tier_from_its_first_day() {
        let tiers = [
            Tier {
                from_day: d("2031-05-12"),
                ..tier(None, 50., None)
            },
            Tier {
                from_day: d("2031-05-19"),
                ..tier(None, 55., None)
            },
        ];
        assert_eq!(tier_for(&tiers, d("2031-05-12")).unwrap().target, 50.);
        assert_eq!(tier_for(&tiers, d("2031-05-26")).unwrap().target, 55.);
        assert_eq!(tier_for(&tiers, d("2031-05-05")).unwrap().target, 50.);
    }
}
