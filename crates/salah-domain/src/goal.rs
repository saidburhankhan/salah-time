//! Period goals with tiered standards and their read-time states.
use crate::error::Error;
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// How a goal takes part in its horizon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Growth,
    Maintenance,
    Process,
    Limit,
}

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

    /// The last day of a goal starting on `starts_on` whose horizon ends on
    /// `day`: a day goal ends that day, a week or month goal with the period
    /// containing it (so a goal's end is always a period end); a goal that
    /// starts after `day` ends with its first period.
    pub fn end_with(self, starts_on: NaiveDate, day: NaiveDate) -> Result<NaiveDate, Error> {
        Ok(self.bounds(day.max(starts_on))?.1)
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

/// What a scope row names: a project, an epic or a routine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Project,
    Epic,
    Routine,
}

/// One project, epic or routine of a goal's include or exclude list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Target {
    pub kind: TargetKind,
    pub id: String,
}

impl Target {
    pub fn project(id: impl Into<String>) -> Self {
        Self {
            kind: TargetKind::Project,
            id: id.into(),
        }
    }
    pub fn epic(id: impl Into<String>) -> Self {
        Self {
            kind: TargetKind::Epic,
            id: id.into(),
        }
    }
    pub fn routine(id: impl Into<String>) -> Self {
        Self {
            kind: TargetKind::Routine,
            id: id.into(),
        }
    }

    /// The session's stored assignment names this target.
    pub fn matches(&self, session: Assignment<'_>) -> bool {
        let id = match self.kind {
            TargetKind::Project => session.project_id,
            TargetKind::Epic => session.epic_id,
            TargetKind::Routine => session.item_id,
        };
        id == Some(self.id.as_str())
    }
}

/// A session's stored assignment as goals read it: its project, epic and
/// task as stamped on the session (a moved task's sessions keep theirs unless
/// the move re-stamped them inside the settle buffer). `epic_id` is set only
/// while that epic is live: a removed epic matches nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Assignment<'a> {
    pub project_id: Option<&'a str>,
    pub epic_id: Option<&'a str>,
    pub item_id: Option<&'a str>,
}

impl<'a> Assignment<'a> {
    /// A session read with its live epic only (the store's report sessions
    /// already drop a removed epic).
    pub fn of(session: &'a crate::tracking::Session) -> Self {
        Self {
            project_id: session.project_id.as_deref(),
            epic_id: session.epic_id.as_deref(),
            item_id: session.item_id.as_deref(),
        }
    }
}

/// The sessions a goal counts: those matching any include target (each
/// session once), or all work without includes; minus those matching an
/// exclude target. Both lists are sorted and free of duplicates. `none`
/// marks empty Counts (both lists empty): the goal counts nothing until it is
/// given Counts again, after a project removal emptied its include list.
#[derive(Clone, Default, Debug, PartialEq, Eq, Hash)]
pub struct Scope {
    pub include: Vec<Target>,
    pub exclude: Vec<Target>,
    pub none: bool,
}

impl Scope {
    /// Sorts and de-duplicates both lists; a target may not be in both.
    pub fn new(mut include: Vec<Target>, mut exclude: Vec<Target>) -> Result<Self, Error> {
        include.sort();
        include.dedup();
        exclude.sort();
        exclude.dedup();
        if include.iter().any(|t| exclude.contains(t)) {
            return Err(Error::validation(
                "exclude",
                "a project, epic or routine cannot be both counted and excluded",
            ));
        }
        Ok(Self {
            include,
            exclude,
            none: false,
        })
    }

    /// Empty Counts: the goal counts nothing and needs Counts.
    pub fn nothing() -> Self {
        Self {
            include: Vec::new(),
            exclude: Vec::new(),
            none: true,
        }
    }

    /// No include rows (and not emptied): the goal counts all work (minus
    /// its excludes).
    pub fn all_work(&self) -> bool {
        self.include.is_empty() && !self.none
    }

    /// The one rule for which sessions a goal counts: any include target
    /// (all work without one) and no exclude target; nothing with empty
    /// Counts. The store's goal query may pre-filter by SQL, but this decides.
    pub fn counts(&self, session: Assignment<'_>) -> bool {
        !self.none
            && (self.include.is_empty() || self.include.iter().any(|t| t.matches(session)))
            && !self.exclude.iter().any(|t| t.matches(session))
    }

    /// The one include target of a single-scope goal.
    pub fn single(&self) -> Option<&Target> {
        match self.include.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    /// The routine of a goal that counts exactly one routine.
    pub fn routine(&self) -> Option<&str> {
        self.single()
            .filter(|t| t.kind == TargetKind::Routine)
            .map(|t| t.id.as_str())
    }
}

/// The scope in force from `from_day` (the first day of a period) until the
/// next row, like tiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeRow {
    pub from_day: NaiveDate,
    pub scope: Scope,
}

/// The scope of the period starting on `first`: the latest row whose
/// `from_day` is on or before it, else the first row (a goal starting inside
/// its first period, like `tier_for`); all work without rows.
pub fn scope_for(rows: &[ScopeRow], first: NaiveDate) -> Scope {
    rows.iter()
        .rev()
        .find(|r| r.from_day <= first)
        .or_else(|| rows.first())
        .map(|r| r.scope.clone())
        .unwrap_or_default()
}

/// A scope target with its stored name and the project it belongs to now
/// (the project itself, an epic's project, a routine's project).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TargetView {
    pub kind: TargetKind,
    pub id: String,
    pub label: String,
    pub project_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ScopeView {
    pub include: Vec<TargetView>,
    pub exclude: Vec<TargetView>,
    pub all_work: bool,
    /// Empty Counts: the scope counts nothing.
    pub none: bool,
    /// The include entries lie in more than one project: report and
    /// checkpoint lists show the goal under each of them.
    pub shared: bool,
}

impl ScopeView {
    /// What a goal counts, the one text every client shows: "Counts: Quran +
    /// Side quest", "Counts: Career except Epic X", "All work except
    /// Fitness", "All work", or "Nothing yet (choose its Counts)" for empty
    /// Counts (`needs_counts`: the goal's current Counts are empty).
    pub fn counts_text(&self, needs_counts: bool) -> String {
        if needs_counts || self.none {
            return "Nothing yet (choose its Counts)".into();
        }
        fn labels(list: &[TargetView]) -> Vec<&str> {
            list.iter()
                .map(|t| t.label.as_str())
                .filter(|l| !l.is_empty())
                .collect()
        }
        let include = labels(&self.include);
        let exclude = labels(&self.exclude);
        let base = if include.is_empty() {
            "All work".to_owned()
        } else {
            format!("Counts: {}", include.join(" + "))
        };
        if exclude.is_empty() {
            base
        } else {
            format!("{base} except {}", exclude.join(", "))
        }
    }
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

    /// How far the value has come, as a fraction (0, 1 or more): value /
    /// ceiling for an `at_most` goal with a ceiling, otherwise value /
    /// target. `None` without a value (or a non-finite result).
    pub fn fraction(&self, direction: Direction, value: Option<f64>) -> Option<f64> {
        let limit = match (direction, self.ceiling) {
            (Direction::AtMost, Some(ceiling)) => ceiling,
            _ => self.target,
        };
        value.map(|v| v / limit).filter(|f| f.is_finite())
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
/// `paused`: the scope's project is paused in the period.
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
    /// The horizon that contains the goal (exactly one).
    pub horizon_id: String,
    /// How the goal takes part in its horizon (optional).
    pub kind: Option<Kind>,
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
    /// Scope history, oldest first; no rows means all work throughout.
    #[serde(skip)]
    pub scopes: Vec<ScopeRow>,
}

impl Goal {
    /// The scope of the period starting on `first`.
    pub fn scope_at(&self, first: NaiveDate) -> Scope {
        scope_for(&self.scopes, first)
    }

    /// The scope in force now (its latest row).
    pub fn current_scope(&self) -> Scope {
        self.scopes
            .last()
            .map(|r| r.scope.clone())
            .unwrap_or_default()
    }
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
    /// The name of the goal's horizon.
    pub horizon_name: String,
    pub paused: bool,
    pub paused_project: Option<PauseProject>,
    #[serde(flatten)]
    pub goal: Goal,
    /// Set only when the viewed scope is a single include (else null).
    pub project_id: Option<String>,
    pub epic_id: Option<String>,
    pub item_id: Option<String>,
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
    /// The include labels joined with " + "; null for all work.
    pub scope_label: Option<String>,
    /// What the goal counts (`ScopeView::counts_text`): the text every
    /// client shows.
    pub counts_text: String,
    /// The scope in force for the viewed period.
    pub scope: ScopeView,
    /// The goal's current Counts are empty (a project removal emptied them):
    /// it counts nothing until it is given Counts again.
    pub needs_counts: bool,
    pub progress: Progress,
    /// `Tier::fraction` of `progress.value` under the viewed tier: 0, 1 or
    /// more; null without a value. Clients draw meters from it.
    pub progress_fraction: Option<f64>,
}

/// One period of `goals.history` with the tier it was scored with.
#[derive(Clone, Debug, Serialize)]
pub struct HistoryRow {
    #[serde(skip)]
    pub paused_project: Option<PauseProject>,
    /// The period's scope; serialized only when it differs from the goal's
    /// current scope.
    #[serde(skip)]
    pub scope_set: Scope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeView>,
    /// `goals.history`: what the period counted (`ScopeView::counts_text` of
    /// its scope); omitted elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts_text: Option<String>,
    #[serde(flatten)]
    pub progress: Progress,
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_fraction_reads_the_ceiling_only_for_at_most() {
        let tier = |ceiling| Tier {
            from_day: NaiveDate::MIN,
            floor: None,
            target: 60.0,
            ceiling,
        };
        assert_eq!(
            tier(None).fraction(Direction::AtLeast, Some(30.0)),
            Some(0.5)
        );
        assert_eq!(
            tier(Some(120.0)).fraction(Direction::AtLeast, Some(90.0)),
            Some(1.5)
        );
        assert_eq!(
            tier(Some(120.0)).fraction(Direction::AtMost, Some(90.0)),
            Some(0.75)
        );
        assert_eq!(
            tier(None).fraction(Direction::AtMost, Some(90.0)),
            Some(1.5)
        );
        assert_eq!(tier(None).fraction(Direction::AtLeast, None), None);
    }

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn a_scope_counts_any_include_and_no_exclude_by_the_stored_assignment() {
        let session = |project, epic, item| Assignment {
            project_id: project,
            epic_id: epic,
            item_id: item,
        };
        let career_task = session(Some("career"), Some("cv"), Some("task"));
        let loose = session(None, None, None);
        let all = Scope::default();
        assert!(all.counts(career_task) && all.counts(loose));
        let all_but_career = Scope::new(vec![], vec![Target::project("career")]).unwrap();
        assert!(!all_but_career.counts(career_task));
        assert!(all_but_career.counts(loose));
        let either = Scope::new(
            vec![Target::project("quran"), Target::epic("cv")],
            vec![Target::routine("task")],
        )
        .unwrap();
        assert!(either.counts(session(Some("career"), Some("cv"), None)));
        assert!(!either.counts(career_task), "the exclude wins");
        assert!(either.counts(session(Some("quran"), None, Some("other"))));
        assert!(!either.counts(loose));
        let routine = Scope::new(vec![Target::routine("task")], vec![]).unwrap();
        assert!(routine.counts(career_task));
        assert!(!routine.counts(session(Some("career"), None, Some("other"))));
        // A removed epic reaches the matcher as no epic.
        let epic = Scope::new(vec![Target::epic("cv")], vec![]).unwrap();
        assert!(!epic.counts(session(Some("career"), None, Some("task"))));
        assert!(!Scope::nothing().counts(career_task));
        assert!(!Scope::nothing().counts(loose));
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

    #[test]
    fn a_goal_ends_at_the_end_of_the_period_containing_its_horizons_end() {
        let end = |period: Period, starts: &str, day: &str| period.end_with(d(starts), d(day));
        // Mid-week (Wednesday) and mid-month: the whole period still counts.
        assert_eq!(
            end(Period::Day, "2031-04-07", "2031-05-07").unwrap(),
            d("2031-05-07")
        );
        assert_eq!(
            end(Period::Week, "2031-04-07", "2031-05-07").unwrap(),
            d("2031-05-11")
        );
        assert_eq!(
            end(Period::Month, "2031-04-01", "2031-05-07").unwrap(),
            d("2031-05-31")
        );
        // Ending on a period's own last day keeps that day.
        assert_eq!(
            end(Period::Week, "2031-04-07", "2031-05-11").unwrap(),
            d("2031-05-11")
        );
        assert_eq!(
            end(Period::Month, "2031-04-01", "2031-04-30").unwrap(),
            d("2031-04-30")
        );
        // Ending on a period's first day still takes the whole period.
        assert_eq!(
            end(Period::Week, "2031-04-07", "2031-05-12").unwrap(),
            d("2031-05-18")
        );
        assert_eq!(
            end(Period::Month, "2031-04-01", "2032-02-01").unwrap(),
            d("2032-02-29")
        );
        // A goal not started by then ends with its first period.
        assert_eq!(
            end(Period::Day, "2031-05-14", "2031-05-07").unwrap(),
            d("2031-05-14")
        );
        assert_eq!(
            end(Period::Week, "2031-05-12", "2031-05-07").unwrap(),
            d("2031-05-18")
        );
        assert_eq!(
            end(Period::Month, "2031-06-01", "2031-05-07").unwrap(),
            d("2031-06-30")
        );
        assert!(end(Period::Week, "2031-04-07", "9999-12-31").is_err());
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

    #[test]
    fn scope_sets_ignore_order_and_a_period_reads_the_latest_set_from_its_first_day() {
        let a = Scope::new(
            vec![
                Target::project("q"),
                Target::project("l"),
                Target::project("q"),
            ],
            vec![],
        )
        .unwrap();
        let b = Scope::new(vec![Target::project("l"), Target::project("q")], vec![]).unwrap();
        assert_eq!(a, b);
        assert!(a.single().is_none() && !a.all_work());
        assert!(Scope::new(vec![Target::epic("e")], vec![Target::epic("e")]).is_err());
        let one = Scope::new(vec![Target::routine("r")], vec![Target::epic("x")]).unwrap();
        assert_eq!(one.routine(), Some("r"));
        let rows = [
            ScopeRow {
                from_day: d("2031-05-12"),
                scope: one.clone(),
            },
            ScopeRow {
                from_day: d("2031-05-19"),
                scope: a.clone(),
            },
        ];
        assert_eq!(scope_for(&rows, d("2031-05-05")), one);
        assert_eq!(scope_for(&[], d("2031-05-05")), Scope::default());
        assert_eq!(scope_for(&rows, d("2031-05-12")), one);
        assert_eq!(scope_for(&rows, d("2031-05-26")), a);
    }
}
