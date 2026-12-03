//! Time edges: week and month goals whose horizon ends mid-period (by
//! `horizon.end`, by `horizon.edit` `ended_on`, and by the final checkpoint
//! on a fixed horizon's last day), and a timezone offset that changes for
//! daylight saving time (Europe/Berlin, +01:00 to +02:00 and back).
use super::{
    Harness, Session,
    horizon_clock::add_horizon,
    phase2::{added, good},
};
use serde_json::{Value, json};

/// A horizon from Monday 2031-04-07 with all-work day, week and month goals
/// added on Day 1, and 15 minutes logged each day 2031-05-05 (Monday) to
/// 2031-05-11 (Sunday). Returns the session at 2031-05-14 (Wednesday) with
/// the horizon and its goals (day, week, month).
fn ending_world(h: &Harness, length: Option<u32>) -> (Session, String, [String; 3]) {
    let mut rpc = Session::open(h, "2031-04-07T12:00:00+05:00");
    let horizon = add_horizon(&mut rpc, "h", "Season", "2031-04-07", length);
    let mut goal = |op: &str, period: &str, floor: u32, target: u32| {
        added(
            &mut rpc,
            "goal.add",
            "goals",
            json!({"op_id":op,"horizon_id":horizon,"period":period,"floor":floor,"target":target}),
        )
    };
    let goals = [
        goal("gd", "day", 5, 10),
        goal("gw", "week", 30, 60),
        goal("gm", "month", 100, 300),
    ];
    drop(rpc);
    let mut rpc = Session::open(h, "2031-05-14T12:00:00+05:00");
    let work = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"p","name":"Work"}),
    );
    for day in 5..=11 {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("s{day}"),"project_id":work,
                   "date":format!("2031-05-{day:02}"),"minutes":15}),
        );
    }
    (rpc, horizon, goals)
}

/// `(from, to, value, state)` of each `goals.history` row.
fn history(
    rpc: &mut Session,
    goal: &str,
    from: &str,
    to: &str,
) -> Vec<(String, String, Value, String)> {
    good(rpc, "goals.history", json!({"id":goal,"from":from,"to":to}))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["from"].as_str().unwrap().to_owned(),
                r["to"].as_str().unwrap().to_owned(),
                r["value"].clone(),
                r["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn row(from: &str, to: &str, value: f64, state: &str) -> (String, String, Value, String) {
    (from.into(), to.into(), json!(value), state.into())
}

fn ends_on(rpc: &mut Session, goal: &str) -> Value {
    good(rpc, "goals.list", json!({"include_ended":true}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == goal)
        .unwrap()["ends_on"]
        .clone()
}

/// Every `ends_on` of `goals` (the ended copies `changed.goals` returns).
fn ended(result: &Value) -> Vec<(Value, Value)> {
    result["changed"]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (g["period"].clone(), g["ends_on"].clone()))
        .collect()
}

/// `(from, to, state)` of each point of a goal's `report.series` buckets.
fn points(series: &Value, goal: &str) -> Vec<(String, String, Value, String)> {
    series["goal_buckets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["goal_id"] == goal)
        .map_or_else(Vec::new, |b| {
            b["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p["from"].as_str().unwrap().to_owned(),
                        p["to"].as_str().unwrap().to_owned(),
                        p["value"].clone(),
                        p["state"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        })
}

fn colours(series: &Value) -> Vec<Value> {
    series["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["colour"].clone())
        .collect()
}

#[test]
fn horizon_end_mid_week_ends_week_and_month_goals_at_their_period_end() {
    let h = Harness::new();
    let (mut rpc, horizon, [day, week, month]) = ending_world(&h, None);
    // Ended on Wednesday 2031-05-07: the week goal keeps its whole week, the
    // month goal its whole month.
    let result = good(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"x","id":horizon,"ended_on":"2031-05-07"}),
    );
    assert_eq!(
        ended(&result),
        [
            (json!("day"), json!("2031-05-07")),
            (json!("week"), json!("2031-05-11")),
            (json!("month"), json!("2031-05-31"))
        ]
    );
    // The last week is scored whole (Thursday to Sunday included): 7 × 15.
    let weeks = history(&mut rpc, &week, "2031-05-01", "2031-05-14");
    assert_eq!(
        weeks.last().unwrap(),
        &row("2031-05-05", "2031-05-11", 105.0, "green")
    );
    assert_eq!(weeks.len(), 2, "no week after the goal's end: {weeks:?}");
    assert_eq!(
        history(&mut rpc, &month, "2031-05-01", "2031-05-14"),
        [row("2031-05-01", "2031-05-31", 105.0, "yellow")]
    );
    let days = history(&mut rpc, &day, "2031-05-01", "2031-05-14");
    assert_eq!(
        days.last().unwrap(),
        &row("2031-05-07", "2031-05-07", 15.0, "green")
    );
    // Weekly series: the week goal's last point is its last week; the day
    // goal is prorated over its three live days of that week (floor 5 × 3,
    // standard 10 × 3) and the month goal is one month.
    let series = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":horizon,"from":"2031-05-01","to":"2031-05-14","interval":"week"}),
    );
    assert_eq!(
        points(&series, &week),
        [
            row("2031-04-28", "2031-05-04", 0.0, "red"),
            row("2031-05-05", "2031-05-11", 105.0, "green")
        ]
    );
    let prorated = &series["goal_buckets"][0]["points"][1];
    assert_eq!(series["goal_buckets"][0]["goal_id"], day.as_str());
    assert_eq!(
        (&prorated["value"], &prorated["floor"], &prorated["target"]),
        (&json!(45.0), &json!(15.0), &json!(30.0))
    );
    assert_eq!(
        points(&series, &month),
        [row("2031-05-01", "2031-05-31", 105.0, "yellow")]
    );
    // The ended horizon's days stop running at its end: the strip still
    // lists the range through today, dimmed (`running: false`) after it.
    let days = colours(&series);
    assert_eq!(days.len(), 14);
    assert_eq!(days[4..7], [json!("green"), json!("green"), json!("green")]);
    let running: Vec<_> = series["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["running"].as_bool().unwrap())
        .collect();
    assert_eq!(running, [[true; 7], [false; 7]].concat());
    assert!(days[7..].iter().all(Value::is_null));
}

#[test]
fn horizon_edit_ended_on_mid_month_then_reopen_keeps_goals_ended() {
    let h = Harness::new();
    let (mut rpc, horizon, [day, week, month]) = ending_world(&h, None);
    // Wednesday 2031-04-16: mid-week and mid-month.
    let result = good(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"x","id":horizon,"ended_on":"2031-04-16"}),
    );
    assert_eq!(
        ended(&result),
        [
            (json!("day"), json!("2031-04-16")),
            (json!("week"), json!("2031-04-20")),
            (json!("month"), json!("2031-04-30"))
        ]
    );
    good(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"y","id":horizon,"ended_on":null}),
    );
    for (goal, end) in [
        (&day, "2031-04-16"),
        (&week, "2031-04-20"),
        (&month, "2031-04-30"),
    ] {
        assert_eq!(ends_on(&mut rpc, goal), end);
    }
    // The last periods have no work; May's sessions are not counted by them.
    assert_eq!(
        history(&mut rpc, &week, "2031-04-14", "2031-05-14"),
        [row("2031-04-14", "2031-04-20", 0.0, "red")]
    );
    assert_eq!(
        history(&mut rpc, &month, "2031-04-14", "2031-05-14"),
        [row("2031-04-01", "2031-04-30", 0.0, "red")]
    );
    assert_eq!(
        history(&mut rpc, &day, "2031-04-14", "2031-05-14")
            .last()
            .unwrap(),
        &row("2031-04-16", "2031-04-16", 0.0, "red")
    );
    // The reopened horizon runs again, but its ended goals score nothing:
    // no points, no colour, and the days after the end keep the streak.
    let series = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":horizon,"from":"2031-05-01","to":"2031-05-14"}),
    );
    assert_eq!(series["goal_buckets"], json!([]));
    assert!(colours(&series).iter().all(Value::is_null));
    let status = good(&mut rpc, "status.get", json!({}));
    assert!(status["day_colour"].is_null());
    // 04-17 to 05-13 closed (27 days) plus today; 04-16 was red.
    assert_eq!(status["streak"], 28);
    let colour = good(
        &mut rpc,
        "horizon.colours",
        json!({"from":"2031-04-16","to":"2031-04-17"}),
    );
    assert_eq!(colour[0]["colour"], "red", "{colour}");
    assert!(colour[1]["colour"].is_null(), "{colour}");
}

#[test]
fn the_final_checkpoint_on_a_mid_week_last_day_ends_goals_at_their_period_end() {
    let h = Harness::new();
    // 31 days from Monday 2031-04-07: Day L is Wednesday 2031-05-07.
    let (mut rpc, horizon, [day, week, month]) = ending_world(&h, Some(31));
    let detail = good(&mut rpc, "horizon.get", json!({"id":horizon}));
    assert_eq!(detail["horizon"]["ends_on"], "2031-05-07");
    let result = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r","horizon_id":horizon,"checkpoint":31,"horizon_decision":"renew"}),
    );
    let changed = ended(&result);
    assert_eq!(
        changed[..3],
        [
            (json!("day"), json!("2031-05-07")),
            (json!("week"), json!("2031-05-11")),
            (json!("month"), json!("2031-05-31"))
        ]
    );
    // The copies start on the first period start on or after Day 1 of the
    // successor (Thursday 2031-05-08), so no period is counted twice.
    let starts: Vec<_> = result["changed"]["goals"].as_array().unwrap()[3..]
        .iter()
        .map(|g| {
            (
                g["period"].clone(),
                g["starts_on"].clone(),
                g["ends_on"].clone(),
            )
        })
        .collect();
    assert_eq!(
        starts,
        [
            (json!("day"), json!("2031-05-08"), Value::Null),
            (json!("week"), json!("2031-05-12"), Value::Null),
            (json!("month"), json!("2031-06-01"), Value::Null)
        ]
    );
    assert_eq!(
        history(&mut rpc, &week, "2031-05-01", "2031-05-14")
            .last()
            .unwrap(),
        &row("2031-05-05", "2031-05-11", 105.0, "green")
    );
    assert_eq!(
        history(&mut rpc, &month, "2031-05-01", "2031-05-14"),
        [row("2031-05-01", "2031-05-31", 105.0, "yellow")]
    );
    assert_eq!(
        history(&mut rpc, &day, "2031-05-01", "2031-05-14")
            .last()
            .unwrap(),
        &row("2031-05-07", "2031-05-07", 15.0, "green")
    );
    let series = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":horizon,"from":"2031-05-01","to":"2031-05-14","interval":"week"}),
    );
    assert_eq!(
        points(&series, &week).last().unwrap(),
        &row("2031-05-05", "2031-05-11", 105.0, "green")
    );
}

/// A timed session from `start` to `end` (RFC 3339) on `project`.
fn timed(h: &Harness, project: &str, op: &str, start: &str, end: &str) -> Value {
    let mut rpc = Session::open(h, start);
    let started = good(
        &mut rpc,
        "session.start",
        json!({"op_id":format!("{op}-start"),"project_id":project}),
    );
    drop(rpc);
    let mut rpc = Session::open(h, end);
    good(
        &mut rpc,
        "session.stop",
        json!({"op_id":format!("{op}-stop")}),
    );
    started["changed"]["sessions"][0].clone()
}

fn set_offset(h: &Harness, at: &str, op: &str, hours: f64) {
    let mut rpc = Session::open(h, at);
    good(
        &mut rpc,
        "config.set",
        json!({"op_id":op,"location":"Berlin","latitude":52.52,"longitude":13.405,
               "timezone_offset":hours,"auto_location":false}),
    );
}

/// Minutes per local hour (the non-zero `by_hour` rows).
fn hours(series: &Value) -> Vec<(u64, u64)> {
    series["by_hour"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["minutes"] != 0)
        .map(|r| (r["hour"].as_u64().unwrap(), r["minutes"].as_u64().unwrap()))
        .collect()
}

fn minutes(series: &Value) -> Vec<(String, Value)> {
    series["periods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["from"].as_str().unwrap().to_owned(), p["minutes"].clone()))
        .collect()
}

/// Berlin moves from +01:00 to +02:00 on Sunday 2027-03-28 (a 23-hour day)
/// and back on Sunday 2027-10-31 (a 25-hour day). Salah keeps one fixed
/// `timezone_offset` in its config; the location sync (or the user) moves
/// it after the change, and `config_history` keeps the old offset for the
/// days before. Sleep is 23:00, so 23:30 already belongs to the next day.
#[test]
fn a_dst_change_keeps_days_hours_series_and_day_n_on_local_dates() {
    let h = Harness::new();
    set_offset(&h, "2027-03-01T12:00:00+05:00", "berlin", 1.0);
    let mut rpc = Session::open(&h, "2027-03-27T12:00:00+01:00");
    let work = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"p","name":"Work"}),
    );
    let horizon = added(
        &mut rpc,
        "horizon.add",
        "horizons",
        json!({"op_id":"h","name":"Year","start_day":"2027-03-22","checkpoint_every":7}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":horizon,"period":"day","target":30}),
    );
    // Day 6 under +01:00; checkpoint 7 is tomorrow, the change day.
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["day"], 6);
    assert_eq!(
        (
            &status["next_checkpoint"]["date"],
            &status["next_checkpoint"]["days_left"]
        ),
        (&json!("2027-03-28"), &json!(1))
    );
    drop(rpc);
    let mut day_of = Vec::new();
    for (op, start, end) in [
        // 22:30 CET on Saturday: Saturday's Isha.
        (
            "a",
            "2027-03-27T22:30:00+01:00",
            "2027-03-27T22:50:00+01:00",
        ),
        // 00:30 CET, before the change at 02:00: already Sunday.
        (
            "b",
            "2027-03-28T00:30:00+01:00",
            "2027-03-28T00:50:00+01:00",
        ),
    ] {
        let s = timed(&h, &work, op, start, end);
        day_of.push((s["day"].clone(), s["block"].clone()));
    }
    set_offset(&h, "2027-03-28T03:30:00+02:00", "cest", 2.0);
    for (op, start, end) in [
        (
            "c",
            "2027-03-28T10:00:00+02:00",
            "2027-03-28T10:30:00+02:00",
        ),
        // 23:30 CEST on Sunday: after Sleep, so Monday.
        (
            "d",
            "2027-03-28T23:30:00+02:00",
            "2027-03-28T23:45:00+02:00",
        ),
    ] {
        let s = timed(&h, &work, op, start, end);
        day_of.push((s["day"].clone(), s["block"].clone()));
    }
    let mut rpc = Session::open(&h, "2027-03-28T12:00:00+02:00");
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["day"], 7);
    assert_eq!(status["checkpoints_due"], 1);
    drop(rpc);
    // Autumn: +02:00 again from the summer, back to +01:00 on 2027-10-31.
    set_offset(&h, "2027-10-29T12:00:00+02:00", "cest2", 2.0);
    for (op, start, end) in [
        (
            "e",
            "2027-10-30T22:30:00+02:00",
            "2027-10-30T22:50:00+02:00",
        ),
        (
            "f",
            "2027-10-30T23:30:00+02:00",
            "2027-10-30T23:50:00+02:00",
        ),
    ] {
        let s = timed(&h, &work, op, start, end);
        day_of.push((s["day"].clone(), s["block"].clone()));
    }
    set_offset(&h, "2027-10-31T03:30:00+01:00", "cet", 1.0);
    let s = timed(
        &h,
        &work,
        "g",
        "2027-10-31T10:00:00+01:00",
        "2027-10-31T10:30:00+01:00",
    );
    day_of.push((s["day"].clone(), s["block"].clone()));
    assert_eq!(
        day_of,
        [
            (json!("2027-03-27"), json!("isha")),
            (json!("2027-03-28"), json!("night")),
            (json!("2027-03-28"), json!("fajr")),
            (json!("2027-03-29"), json!("night")),
            (json!("2027-10-30"), json!("isha")),
            (json!("2027-10-31"), json!("night")),
            (json!("2027-10-31"), json!("fajr")),
        ]
    );

    let mut rpc = Session::open(&h, "2027-11-02T12:00:00+01:00");
    let series = |rpc: &mut Session, mut params: Value| {
        params["horizon_id"] = json!(horizon);
        good(rpc, "report.series", params)
    };
    // by_hour reads each day's own offset. Days before a change keep the old
    // one (Saturday 22:30 CET is hour 22; Saturday 22:30 CEST in October too)
    // and the change day reads the new one (10:00 CEST, 10:00 CET).
    // One offset per day: the 00:30 CET session before the spring change
    // shows at 01 (+02:00) and the 23:30 CEST one before the autumn change
    // at 22 (+01:00). Salah stores no offset per session.
    let day = |rpc: &mut Session, d: &str| series(rpc, json!({"range":"day","anchor":d}));
    assert_eq!(hours(&day(&mut rpc, "2027-03-27")), [(22, 20)]);
    assert_eq!(hours(&day(&mut rpc, "2027-03-28")), [(1, 20), (10, 30)]);
    assert_eq!(hours(&day(&mut rpc, "2027-03-29")), [(23, 15)]);
    assert_eq!(hours(&day(&mut rpc, "2027-10-30")), [(22, 20)]);
    assert_eq!(hours(&day(&mut rpc, "2027-10-31")), [(10, 30), (22, 20)]);
    let insights = good(
        &mut rpc,
        "insights.get",
        json!({"from":"2027-10-31","to":"2027-10-31"}),
    );
    let by_hour: Vec<_> = insights["by_hour"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["minutes"] != 0)
        .map(|r| (r["hour"].clone(), r["minutes"].clone()))
        .collect();
    assert_eq!(by_hour, [(json!(10), json!(30)), (json!(22), json!(20))]);
    // Day and week periods across each change: every minute on its own day.
    let spring = series(
        &mut rpc,
        json!({"range":"custom","from":"2027-03-26","to":"2027-03-30","show_by":"day"}),
    );
    assert_eq!(
        minutes(&spring),
        [
            ("2027-03-26".into(), json!(0)),
            ("2027-03-27".into(), json!(20)),
            ("2027-03-28".into(), json!(50)),
            ("2027-03-29".into(), json!(15)),
            ("2027-03-30".into(), json!(0)),
        ]
    );
    let weeks = series(
        &mut rpc,
        json!({"range":"custom","from":"2027-03-22","to":"2027-11-07","show_by":"week"}),
    );
    let weeks = minutes(&weeks);
    assert_eq!(weeks[0], ("2027-03-22".into(), json!(70)));
    assert_eq!(weeks[1], ("2027-03-29".into(), json!(15)));
    assert_eq!(weeks[31], ("2027-10-25".into(), json!(70)));
    assert_eq!(
        weeks
            .iter()
            .map(|(_, m)| m.as_u64().unwrap_or(0))
            .sum::<u64>(),
        155
    );
    // Day N and checkpoints are calendar days, whatever the offset.
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["day"], 226);
    let detail = good(&mut rpc, "horizon.get", json!({"id":horizon}));
    let checkpoints = detail["checkpoints"].as_array().unwrap();
    assert_eq!(checkpoints[0]["date"], "2027-03-28");
    assert_eq!(checkpoints[31]["date"], "2027-10-31");
    assert_eq!(checkpoints[31]["checkpoint"], 224);
    let colours = good(
        &mut rpc,
        "horizon.colours",
        json!({"from":"2027-03-27","to":"2027-03-29"}),
    );
    let colours: Vec<_> = colours
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["colour"].clone())
        .collect();
    assert_eq!(colours, [json!("red"), json!("green"), json!("red")]);
}
