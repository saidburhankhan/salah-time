use super::*;
use crate::goal::{Progress, Scope, ScopeView, TargetView};
use chrono::{DateTime, Utc};

const TODAY: NaiveDate = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn horizon(start: &str, length: Option<u32>, block_days: u32) -> Horizon {
    Horizon {
        id: "h".into(),
        name: "H".into(),
        start_day: d(start),
        length_days: length,
        checkpoint_every: 100,
        block_days,
        outcome: None,
        position: 0,
        ended_on: None,
        created_at: DateTime::<Utc>::default(),
        updated_at: DateTime::<Utc>::default(),
        deleted_at: None,
        version: 1,
    }
}

fn goal(period: Period, direction: Direction, metric: bool) -> Goal {
    Goal {
        id: "g".into(),
        horizon_id: "h".into(),
        kind: None,
        period,
        metric_id: metric.then(|| "m".into()),
        direction,
        starts_on: d("2026-01-01"),
        ends_on: None,
        position: 0,
        created_at: DateTime::<Utc>::default(),
        updated_at: DateTime::<Utc>::default(),
        deleted_at: None,
        version: 1,
        tiers: vec![],
        scopes: vec![],
    }
}

fn row(
    from: &str,
    to: &str,
    value: f64,
    state: State,
    tiers: (Option<f64>, f64, Option<f64>),
) -> HistoryRow {
    HistoryRow {
        paused_project: None,
        scope_set: Scope::default(),
        scope: None,
        counts_text: None,
        progress: Progress {
            from: d(from),
            to: d(to),
            value: Some(value),
            state,
            error: None,
        },
        floor: tiers.0,
        target: tiers.1,
        ceiling: tiers.2,
    }
}

fn day_rows(
    from: &str,
    values: &[f64],
    state: State,
    tiers: (Option<f64>, f64, Option<f64>),
) -> Vec<HistoryRow> {
    let mut day = d(from);
    values
        .iter()
        .map(|v| {
            let r = row(&day.to_string(), &day.to_string(), *v, state, tiers);
            day = day.succ_opt().unwrap();
            r
        })
        .collect()
}

type Days2 = Option<(NaiveDate, NaiveDate)>;

fn step(r: &ResolvedRange) -> (Days2, Days2) {
    (
        r.prev.map(|s| (s.from, s.to)),
        r.next.map(|s| (s.from, s.to)),
    )
}

fn span(a: &str, b: &str) -> Option<(NaiveDate, NaiveDate)> {
    Some((d(a), d(b)))
}

#[test]
fn day_range_steps_by_one_day_inside_the_horizon_and_through_today() {
    let h = horizon("2026-11-01", Some(100), 30);
    let today = d("2026-12-03");
    let r = resolve(&h, RangeKind::Day, None, None, None, today).unwrap();
    assert_eq!((r.from, r.to), (today, today));
    assert_eq!(r.label, "Thu 3 Dec 2026");
    assert_eq!(
        step(&r),
        (span("2026-12-02", "2026-12-02"), None),
        "nothing after today"
    );
    assert_eq!(r.show_by, ShowBy::Hour);
    assert_eq!(r.allowed_show_by, [ShowBy::Hour]);
    let first = resolve(&h, RangeKind::Day, Some(d("2026-10-01")), None, None, today).unwrap();
    assert_eq!(first.from, d("2026-11-01"), "clamped to Day 1");
    assert_eq!(step(&first), (None, span("2026-11-02", "2026-11-02")));
    let later = resolve(&h, RangeKind::Day, Some(d("2027-01-01")), None, None, today).unwrap();
    assert_eq!(later.from, today, "clamped to today");
    assert!(resolve(&h, RangeKind::Day, None, None, Some(ShowBy::Day), today).is_err());
}

#[test]
fn week_range_is_monday_first_whole_and_clipped_to_the_horizon() {
    let h = horizon("2026-11-04", Some(100), 30);
    let today = d("2026-12-03");
    let r = resolve(&h, RangeKind::Week, None, None, None, today).unwrap();
    assert_eq!(
        (r.from, r.to),
        (d("2026-11-30"), d("2026-12-06")),
        "past today"
    );
    assert_eq!(r.label, "30 Nov–6 Dec 2026");
    assert_eq!(step(&r), (span("2026-11-23", "2026-11-29"), None));
    assert_eq!(r.show_by, ShowBy::Day);
    // The first week starts on a Wednesday: Day 1 onwards, nothing before.
    let first = resolve(
        &h,
        RangeKind::Week,
        Some(d("2026-11-05")),
        None,
        None,
        today,
    )
    .unwrap();
    assert_eq!((first.from, first.to), (d("2026-11-04"), d("2026-11-08")));
    assert_eq!(step(&first), (None, span("2026-11-09", "2026-11-15")));
    // A horizon ending mid-week (Day 30 is a Friday).
    let ended = horizon("2026-10-01", Some(30), 30);
    let last = resolve(&ended, RangeKind::Week, None, None, None, today).unwrap();
    assert_eq!((last.from, last.to), (d("2026-10-26"), d("2026-10-30")));
    assert_eq!(step(&last), (span("2026-10-19", "2026-10-25"), None));
    assert!(resolve(&h, RangeKind::Week, None, None, Some(ShowBy::Week), today).is_err());
}

#[test]
fn month_range_is_the_calendar_month_with_day_or_week_buckets() {
    let h = horizon("2026-10-15", None, 100);
    let today = d("2026-12-03");
    let r = resolve(
        &h,
        RangeKind::Month,
        Some(d("2026-11-20")),
        None,
        None,
        today,
    )
    .unwrap();
    assert_eq!((r.from, r.to), (d("2026-11-01"), d("2026-11-30")));
    assert_eq!(r.label, "November 2026");
    assert_eq!(
        step(&r),
        (
            span("2026-10-15", "2026-10-31"),
            span("2026-12-01", "2026-12-31")
        ),
        "the previous month starts at Day 1"
    );
    assert_eq!(r.allowed_show_by, [ShowBy::Day, ShowBy::Week]);
    let weeks = resolve(&h, RangeKind::Month, None, None, Some(ShowBy::Week), today).unwrap();
    assert_eq!((weeks.from, weeks.to), (d("2026-12-01"), d("2026-12-31")));
    assert_eq!(weeks.show_by, ShowBy::Week);
    assert_eq!(weeks.next, None);
    let first = resolve(
        &h,
        RangeKind::Month,
        Some(d("2026-10-20")),
        None,
        None,
        today,
    )
    .unwrap();
    assert_eq!(first.from, d("2026-10-15"));
    assert_eq!(first.prev, None);
    assert!(resolve(&h, RangeKind::Month, None, None, Some(ShowBy::Month), today).is_err());
}

#[test]
fn block_range_uses_the_effective_block_size_and_the_horizon_end() {
    // 45 days in blocks of 30: block 2 is Days 31–45.
    let h = horizon("2026-10-01", Some(45), 30);
    let today = d("2026-12-03");
    let r = resolve(&h, RangeKind::Block, None, None, None, today).unwrap();
    assert_eq!((r.from, r.to), (d("2026-10-31"), d("2026-11-14")));
    assert_eq!(r.label, "Block 2: 31 Oct–14 Nov 2026");
    assert_eq!(step(&r), (span("2026-10-01", "2026-10-30"), None));
    assert_eq!(r.show_by, ShowBy::Week);
    let one = resolve(
        &h,
        RangeKind::Block,
        Some(d("2026-10-05")),
        None,
        None,
        today,
    )
    .unwrap();
    assert_eq!((one.from, one.to), (d("2026-10-01"), d("2026-10-30")));
    assert_eq!(step(&one), (None, span("2026-10-31", "2026-11-14")));
    // Shorter than its block: one block covers the whole horizon.
    let short = horizon("2026-11-20", Some(10), 30);
    let s = resolve(&short, RangeKind::Block, None, None, None, today).unwrap();
    assert_eq!((s.from, s.to), (d("2026-11-20"), d("2026-11-29")));
    assert_eq!(
        h.block_bounds(2).unwrap(),
        (d("2026-10-31"), d("2026-11-29"))
    );
    assert!(h.block_bounds(0).is_err());
    // A running block reaches past today.
    let open = horizon("2026-11-20", None, 30);
    let r = resolve(&open, RangeKind::Block, None, None, None, today).unwrap();
    assert_eq!((r.from, r.to), (d("2026-11-20"), d("2026-12-19")));
    assert_eq!(step(&r), (None, None));
}

#[test]
fn all_and_custom_ranges_clip_to_today_and_custom_steps_by_its_length() {
    let h = horizon("2026-01-01", None, 100);
    let today = d("2026-12-03");
    let all = resolve(&h, RangeKind::All, None, None, None, today).unwrap();
    assert_eq!((all.from, all.to), (d("2026-01-01"), today));
    assert_eq!(all.label, "1 Jan–3 Dec 2026");
    assert_eq!(step(&all), (None, None));
    assert_eq!(all.show_by, ShowBy::Week, "337 days");
    let custom = |a: &str, b: &str| {
        resolve(&h, RangeKind::Custom, None, Some((d(a), d(b))), None, today).unwrap()
    };
    let c = custom("2025-12-01", "2026-01-31");
    assert_eq!((c.from, c.to), (d("2026-01-01"), d("2026-01-31")));
    assert_eq!(c.show_by, ShowBy::Day);
    assert_eq!(step(&c), (None, span("2026-02-01", "2026-03-03")));
    let c = custom("2026-11-01", "2027-02-01");
    assert_eq!(c.to, today);
    assert_eq!(c.label, "1 Nov–3 Dec 2026");
    assert_eq!(step(&c), (span("2026-09-29", "2026-10-31"), None));
    // Near an edge the step keeps its length inside the span.
    let c = custom("2026-01-05", "2026-01-14");
    assert_eq!(
        step(&c),
        (
            span("2026-01-01", "2026-01-10"),
            span("2026-01-15", "2026-01-24")
        )
    );
    let c = custom("2026-11-20", "2026-11-29");
    assert_eq!(step(&c).1, span("2026-11-24", "2026-12-03"));
    let def = resolve(&h, RangeKind::Custom, None, None, None, today).unwrap();
    assert_eq!((def.from, def.to), (d("2026-11-04"), today));
    assert!(
        resolve(
            &h,
            RangeKind::Custom,
            None,
            Some((d("2026-02-01"), d("2026-01-01"))),
            None,
            today
        )
        .is_err()
    );
    // Long All: by month.
    let old = horizon("2024-01-01", None, 100);
    let r = resolve(&old, RangeKind::All, None, None, None, today).unwrap();
    assert_eq!(r.show_by, ShowBy::Month);
    assert_eq!(r.label, "1 Jan 2024–3 Dec 2026");
    // Before Day 1: Day 1's week.
    let ahead = horizon("2027-01-01", None, 100);
    let r = resolve(&ahead, RangeKind::Week, None, None, None, today).unwrap();
    assert_eq!((r.from, r.to), (d("2027-01-01"), d("2027-01-03")));
    assert_eq!(step(&r), (None, None));
}

#[test]
fn future_points_carry_tiers_without_value_or_state() {
    let g = Goal {
        tiers: vec![Tier {
            from_day: d("2026-01-01"),
            floor: Some(15.0),
            target: 60.0,
            ceiling: None,
        }],
        ..goal(Period::Day, Direction::AtLeast, false)
    };
    let rows = day_rows(
        "2026-11-30",
        &[30.0, 70.0],
        State::Yellow,
        (Some(15.0), 60.0, None),
    );
    let today = d("2026-12-01");
    let days = buckets(d("2026-11-30"), d("2026-12-06"), Interval::Day).unwrap();
    let p = goal_points(&g, &rows, &days, Interval::Day, today);
    assert_eq!(p.len(), 7);
    assert_eq!(
        (p[2].from, p[2].value, p[2].state),
        (d("2026-12-02"), None, None)
    );
    assert_eq!((p[2].target, p[2].floor), (60.0, Some(15.0)));
    let weeks = buckets(d("2026-11-30"), d("2026-12-13"), Interval::Week).unwrap();
    let p = goal_points(&g, &rows, &weeks, Interval::Week, today);
    assert_eq!(p[0].state, Some(State::Yellow), "100 of 120 so far");
    assert_eq!(
        (p[1].value, p[1].state, p[1].target, p[1].floor),
        (None, None, 420.0, Some(105.0))
    );
}

#[test]
fn buckets_split_into_partial_weeks_and_calendar_months() {
    let weeks = buckets(d("2026-11-04"), d("2026-12-03"), Interval::Week).unwrap();
    let spans: Vec<_> = weeks.iter().map(|b| (b.from, b.to, b.partial)).collect();
    assert_eq!(
        spans,
        [
            (d("2026-11-04"), d("2026-11-08"), true),
            (d("2026-11-09"), d("2026-11-15"), false),
            (d("2026-11-16"), d("2026-11-22"), false),
            (d("2026-11-23"), d("2026-11-29"), false),
            (d("2026-11-30"), d("2026-12-03"), true),
        ]
    );
    assert_eq!(weeks[0].label, "4–8 Nov");
    assert_eq!(weeks[4].label, "30 Nov–3 Dec");
    let months = buckets(d("2026-01-15"), d("2026-03-31"), Interval::Month).unwrap();
    let spans: Vec<_> = months.iter().map(|b| (b.from, b.to, b.partial)).collect();
    assert_eq!(
        spans,
        [
            (d("2026-01-15"), d("2026-01-31"), true),
            (d("2026-02-01"), d("2026-02-28"), false),
            (d("2026-03-01"), d("2026-03-31"), false),
        ]
    );
    assert_eq!(months[1].label, "Feb 2026");
    let days = buckets(d("2026-12-03"), d("2026-12-03"), Interval::Day).unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].label, "Thu 3 Dec");
    assert!(!days[0].partial);
    assert_eq!(
        span_label(d("2026-12-28"), d("2027-01-03"), false),
        "28 Dec–3 Jan"
    );
    assert_eq!(
        span_label(d("2026-12-28"), d("2027-01-03"), true),
        "28 Dec 2026–3 Jan 2027"
    );
}

#[test]
fn day_goal_by_week_sums_and_keeps_the_yellow_and_over_bands() {
    let g = goal(Period::Day, Direction::AtLeast, false);
    // Floor 15, target 60, ceiling 150 per day.
    let tiers = (Some(15.0), 60.0, Some(150.0));
    let mut rows = day_rows("2026-11-30", &[30.0, 30.0, 30.0], State::Yellow, tiers);
    rows.extend(day_rows("2026-12-07", &[200.0, 200.0], State::Over, tiers));
    rows.extend(day_rows("2026-12-14", &[60.0, 0.0], State::Green, tiers));
    let b = buckets(d("2026-11-30"), d("2026-12-20"), Interval::Week).unwrap();
    let p = goal_points(&g, &rows, &b, Interval::Week, TODAY);
    assert_eq!(p.len(), 3);
    // 90 of 180, floor 45: yellow.
    assert_eq!(
        (p[0].value, p[0].target, p[0].floor, p[0].ceiling),
        (Some(90.0), 180.0, Some(45.0), Some(450.0))
    );
    assert_eq!(p[0].state, Some(State::Yellow));
    // 400 over a ceiling of 300.
    assert_eq!(p[1].state, Some(State::Over));
    // 60 of 120, floor 30.
    assert_eq!(p[2].state, Some(State::Yellow));
    // Without floors: red below the target, no floor; without a ceiling on
    // every period: no over.
    let mut plain = day_rows("2026-11-30", &[50.0], State::Red, (None, 60.0, None));
    plain.extend(day_rows(
        "2026-12-01",
        &[500.0],
        State::Over,
        (None, 60.0, Some(100.0)),
    ));
    let p = goal_points(&g, &plain, &b, Interval::Week, TODAY);
    assert_eq!((p[0].floor, p[0].ceiling), (None, None));
    assert_eq!(p[0].state, Some(State::Green));
}

#[test]
fn at_most_buckets_keep_the_yellow_band() {
    let g = goal(Period::Day, Direction::AtMost, false);
    let tiers = (None, 30.0, Some(60.0));
    let b = buckets(d("2026-11-30"), d("2026-12-06"), Interval::Week).unwrap();
    let rows = day_rows("2026-11-30", &[40.0, 40.0], State::Yellow, tiers);
    let p = goal_points(&g, &rows, &b, Interval::Week, TODAY);
    // 80 against target 60 and ceiling 120: yellow.
    assert_eq!(
        (p[0].target, p[0].ceiling, p[0].floor),
        (60.0, Some(120.0), None)
    );
    assert_eq!(p[0].state, Some(State::Yellow));
    let rows = day_rows("2026-11-30", &[100.0, 40.0], State::Red, tiers);
    assert_eq!(
        goal_points(&g, &rows, &b, Interval::Week, TODAY)[0].state,
        Some(State::Red)
    );
    let rows = day_rows("2026-11-30", &[10.0, 20.0], State::Green, tiers);
    assert_eq!(
        goal_points(&g, &rows, &b, Interval::Week, TODAY)[0].state,
        Some(State::Green)
    );
    // Without a ceiling: no yellow band.
    let rows = day_rows("2026-11-30", &[40.0], State::Red, (None, 30.0, None));
    assert_eq!(
        goal_points(&g, &rows, &b, Interval::Week, TODAY)[0].state,
        Some(State::Red)
    );
}

#[test]
fn paused_periods_leave_the_sums_and_empty_buckets_have_no_point() {
    let g = goal(Period::Day, Direction::AtLeast, false);
    let tiers = (None, 60.0, None);
    let mut rows = day_rows("2026-11-30", &[0.0, 0.0], State::Paused, tiers);
    rows.extend(day_rows("2026-12-02", &[60.0], State::Green, tiers));
    rows.extend(day_rows("2026-12-07", &[0.0], State::Paused, tiers));
    let b = buckets(d("2026-11-30"), d("2026-12-20"), Interval::Week).unwrap();
    let p = goal_points(&g, &rows, &b, Interval::Week, TODAY);
    assert_eq!(p.len(), 2, "the third week has no period");
    // Only the live day counts: 60 of 60.
    assert_eq!(
        (p[0].value, p[0].target, p[0].state),
        (Some(60.0), 60.0, Some(State::Green))
    );
    assert_eq!(p[1].state, Some(State::Paused));
}

#[test]
fn month_buckets_take_week_periods_by_their_first_day_in_the_range() {
    let g = goal(Period::Week, Direction::AtLeast, false);
    let tiers = (None, 100.0, None);
    // The week of 30 Nov–6 Dec belongs to November's bucket (its first day).
    let rows = vec![
        row("2026-11-23", "2026-11-29", 100.0, State::Green, tiers),
        row("2026-11-30", "2026-12-06", 50.0, State::Red, tiers),
        row("2026-12-07", "2026-12-13", 100.0, State::Green, tiers),
    ];
    let b = buckets(d("2026-11-25"), d("2026-12-31"), Interval::Month).unwrap();
    let p = goal_points(&g, &rows, &b, Interval::Month, TODAY);
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].from, p[0].to), (d("2026-11-25"), d("2026-11-30")));
    assert_eq!(
        (p[0].value, p[0].target, p[0].state),
        (Some(150.0), 200.0, Some(State::Red))
    );
    assert_eq!((p[1].value, p[1].state), (Some(100.0), Some(State::Green)));
}

#[test]
fn metric_and_long_period_goals_keep_their_own_periods() {
    let tiers = (None, 100.0, None);
    let weeks = vec![
        row("2026-11-30", "2026-12-06", 50.0, State::Red, tiers),
        row("2026-12-07", "2026-12-13", 150.0, State::Green, tiers),
    ];
    let b = buckets(d("2026-11-30"), d("2026-12-13"), Interval::Day).unwrap();
    let g = goal(Period::Week, Direction::AtLeast, false);
    let p = goal_points(&g, &weeks, &b, Interval::Day, TODAY);
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[0].from, p[0].to, p[0].state),
        (d("2026-11-30"), d("2026-12-06"), Some(State::Red))
    );
    let m = goal(Period::Day, Direction::AtLeast, true);
    let days = day_rows("2026-11-30", &[1.0, 2.0], State::Red, tiers);
    let wb = buckets(d("2026-11-30"), d("2026-12-06"), Interval::Week).unwrap();
    assert_eq!(goal_points(&m, &days, &wb, Interval::Week, TODAY).len(), 2);
}

#[test]
fn counts_text_is_one_wording() {
    let target = |label: &str| TargetView {
        kind: crate::goal::TargetKind::Project,
        id: label.into(),
        label: label.into(),
        project_id: None,
    };
    let view = |include: Vec<TargetView>, exclude: Vec<TargetView>, none: bool| ScopeView {
        all_work: include.is_empty() && !none,
        include,
        exclude,
        none,
        shared: false,
    };
    let quran = view(vec![target("Quran"), target("Side quest")], vec![], false);
    assert_eq!(quran.counts_text(false), "Counts: Quran + Side quest");
    let except = view(vec![], vec![target("Fitness")], false);
    assert_eq!(except.counts_text(false), "All work except Fitness");
    assert_eq!(view(vec![], vec![], false).counts_text(false), "All work");
    let career = view(vec![target("Career")], vec![target("Epic X")], false);
    assert_eq!(career.counts_text(false), "Counts: Career except Epic X");
    assert_eq!(
        view(vec![], vec![], true).counts_text(false),
        "Nothing yet (choose its Counts)"
    );
    assert_eq!(quran.counts_text(true), "Nothing yet (choose its Counts)");
}
