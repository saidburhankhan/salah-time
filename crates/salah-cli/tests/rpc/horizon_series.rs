//! Item 8: the Reports page's horizon cards (`report.horizons`) and one
//! horizon's charts (`report.series`), whose minutes equal `stats.table`.
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

pub(super) struct World {
    pub(super) harness: Harness,
    pub(super) quran_h: String,
    pub(super) health_h: String,
    pub(super) quran: String,
}

pub(super) fn world() -> World {
    let harness = Harness::new();
    let mut rpc = Session::open(&harness, "2031-04-01T12:00:00+05:00");
    let old = add_horizon(&mut rpc, "old", "Old", "2031-04-01", None);
    let quran_h = add_horizon(&mut rpc, "hq", "Quran", "2031-05-01", Some(100));
    let health_h = add_horizon(&mut rpc, "hh", "Health", "2031-05-05", Some(40));
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran","color":"#4c8bf5"}),
    );
    let health = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"he","name":"Health"}),
    );
    let work = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"w","name":"Work"}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"go","horizon_id":old,"project_id":quran,"period":"day","target":10}),
    );
    drop(rpc);
    let mut rpc = Session::open(&harness, "2031-05-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"end","id":old,"ended_on":"2031-04-20"}),
    );
    for (op, params) in [
        (
            "g1",
            json!({"horizon_id":quran_h,"kind":"growth","project_id":quran,"period":"day",
                   "floor":15,"target":60,"ceiling":150}),
        ),
        (
            "g2",
            json!({"horizon_id":quran_h,"project_id":quran,"period":"week","target":280}),
        ),
        (
            "g3",
            json!({"horizon_id":health_h,"project_id":health,"period":"day","target":30}),
        ),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "goal.add", params);
    }
    drop(rpc);
    // A timed session from 07:00 to 07:40 on 13 May.
    let mut rpc = Session::open(&harness, "2031-05-13T07:00:00+05:00");
    good(
        &mut rpc,
        "session.start",
        json!({"op_id":"timer","project_id":quran}),
    );
    drop(rpc);
    let mut rpc = Session::open(&harness, "2031-05-13T07:40:00+05:00");
    good(&mut rpc, "session.stop", json!({"op_id":"stop"}));
    drop(rpc);
    let mut rpc = Session::open(&harness, NOW);
    for (op, project, date, minutes) in [
        ("s1", &quran, "2031-05-02", 60),
        ("s2", &quran, "2031-05-06", 10),
        ("s3", &quran, "2031-05-12", 30),
        ("s4", &quran, "2031-05-13", 120),
        ("s5", &work, "2031-05-13", 120),
        ("s6", &health, "2031-05-13", 30),
        ("s7", &quran, "2031-05-14", 20),
    ] {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":op,"project_id":project,"date":date,"minutes":minutes}),
        );
    }
    World {
        harness,
        quran_h,
        health_h,
        quran,
    }
}

/// `stats.table` minutes of one project by `group`, keyed by the row's first day.
fn table(
    rpc: &mut Session,
    from: &str,
    to: &str,
    project: &str,
    group: &str,
) -> Vec<(Value, Value)> {
    good(
        rpc,
        "stats.table",
        json!({"from":from,"to":to,"project_id":project,"group":group}),
    )["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["from"].clone(), r["minutes"].clone()))
        .collect()
}

fn bars(series: &Value) -> Vec<(Value, Value)> {
    series["periods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            // Periods after today have no minutes (stats.table reads 0).
            let minutes = match &p["minutes"] {
                Value::Null => {
                    assert!(p["from"].as_str().unwrap() > "2031-05-14", "{p}");
                    json!(0)
                }
                m => m.clone(),
            };
            (p["from"].clone(), minutes)
        })
        .collect()
}

#[test]
fn report_series_minutes_equal_stats_table() {
    let w = world();
    let mut rpc = Session::open(&w.harness, NOW);
    let mut fixtures = Fixtures::default();
    let days = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-01","to":"2031-05-31","interval":"day"}),
    );
    assert_eq!(days["periods"].as_array().unwrap().len(), 31);
    assert_eq!(
        bars(&days),
        table(&mut rpc, "2031-05-01", "2031-05-31", &w.quran, "day")
    );
    let weeks = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-01","to":"2031-05-31","interval":"week"}),
    );
    // Weeks are Monday to Sunday, clipped to the range like stats.table's.
    assert_eq!(weeks["periods"][0]["from"], "2031-05-01");
    assert_eq!(weeks["periods"][0]["to"], "2031-05-04");
    assert_eq!(
        bars(&weeks),
        table(&mut rpc, "2031-05-01", "2031-05-31", &w.quran, "week")
    );
    let total = good(
        &mut rpc,
        "stats.table",
        json!({"from":"2031-05-01","to":"2031-05-31","project_id":w.quran}),
    )["totals"]["minutes"]
        .clone();
    assert_eq!(days["minutes"], total);
    assert_eq!(weeks["minutes"], total);
    assert_eq!(total, 280);

    // Only the timed session has an hour; Work and Health never count here.
    assert_eq!(days["by_hour"].as_array().unwrap().len(), 24);
    assert_eq!(days["by_hour"][7]["minutes"], 40);
    let hours: i64 = days["by_hour"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["minutes"].as_i64().unwrap())
        .sum();
    assert_eq!(hours, 40);

    // Day bars: the horizon's day colour, none in the future; floor and
    // standard sum the day goal and the week goal's share of the day.
    let day = |n: usize| days["periods"][n].clone();
    assert_eq!(day(12)["from"], "2031-05-13");
    assert_eq!(day(12)["minutes"], 160);
    assert_eq!(day(12)["colour"], "green");
    assert_eq!(day(12)["over"], true);
    assert_eq!(day(13)["colour"], "yellow");
    assert!(day(14)["colour"].is_null());
    assert_eq!(day(12)["target"], 100.0);
    assert_eq!(day(12)["floor"], 55.0);
    // A day after today: the goals' current tiers.
    assert_eq!(day(20)["target"], 100.0);
    assert_eq!(day(20)["floor"], 55.0);
    assert_eq!(days["days"].as_array().unwrap().len(), 14);
    assert_eq!(days["goals"].as_array().unwrap().len(), 2);
    assert_eq!(days["checkpoints"][0]["checkpoint"], 50);
    // Week bars take the week goal's state: 210 of 280 is red.
    assert_eq!(weeks["periods"][2]["from"], "2031-05-12");
    assert_eq!(weeks["periods"][2]["minutes"], 210);
    assert_eq!(weeks["periods"][2]["colour"], "red");
    // A week bar's ticks sum the bucket: the day goal × 7 plus the week goal.
    assert_eq!(weeks["periods"][2]["target"], 700.0);
    assert_eq!(weeks["periods"][2]["floor"], 385.0);
    // The horizon's last week: only its 5 days inside (4–8 Aug), the week
    // goal prorated.
    let end = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-08-04","to":"2031-08-10","interval":"week"}),
    );
    assert_eq!(end["periods"][0]["target"], 500.0);
    assert_eq!(end["periods"][0]["floor"], 275.0);
    // Only a single-day range lists its sessions.
    assert_eq!(days["sessions"], json!([]));

    fixtures.check(
        "report_series",
        rpc.request(
            "report.series",
            json!({"horizon_id":w.quran_h,"from":"2031-05-12","to":"2031-05-18"}),
        ),
    );

    // Another horizon reads its own goals' scope.
    let health = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.health_h,"from":"2031-05-12","to":"2031-05-18"}),
    );
    assert_eq!(health["minutes"], 30);
    assert_eq!(health["periods"][1]["colour"], "green");

    bad(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"1931-01-01","to":"2031-05-31"}),
        "validation",
        Some("from"),
    );
    bad(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-31","to":"2031-05-01"}),
        "validation",
        Some("to"),
    );
    bad(
        &mut rpc,
        "report.series",
        json!({"horizon_id":"missing","from":"2031-05-01","to":"2031-05-31"}),
        "not_found",
        None,
    );
    bad(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-01","to":"2031-05-31","interval":"year"}),
        "validation",
        None,
    );
}

#[test]
fn report_horizons_lists_cards_with_week_colours_and_streak() {
    let w = world();
    let mut rpc = Session::open(&w.harness, NOW);
    let cards = Fixtures::default().check(
        "report_horizons",
        rpc.request("report.horizons", json!({"include_ended":true})),
    );
    let names: Vec<_> = cards
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["horizon"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Old", "Quran", "Health"]);
    let quran = &cards[1];
    assert_eq!(quran["horizon"]["day"], 14);
    assert_eq!(quran["week"]["from"], "2031-05-12");
    assert_eq!(quran["week"]["to"], "2031-05-18");
    // 12 May yellow (30), 13 May over (160), today yellow so far (20).
    assert_eq!(quran["week"]["red"], 0);
    assert_eq!(quran["week"]["yellow"], 2);
    assert_eq!(quran["week"]["green"], 1);
    assert_eq!(quran["week"]["over"], 1);
    assert_eq!(quran["colour"], "yellow");
    assert_eq!(quran["streak"], 3);
    assert_eq!(quran["horizon"]["next_checkpoint"]["checkpoint"], 50);
    // Health: green on 13 May only, red around it.
    assert_eq!(cards[2]["streak"], 1);
    assert_eq!(cards[2]["week"]["red"], 2);
    assert_eq!(cards[2]["week"]["green"], 1);
    // Old ended on 20 April: its last day's streak, nothing this week.
    assert_eq!(cards[0]["horizon"]["ended_on"], "2031-04-20");
    assert_eq!(cards[0]["week"]["red"], 0);
    let live = good(&mut rpc, "report.horizons", json!({}));
    assert_eq!(live.as_array().unwrap().len(), 2);
}

/// Item 10: a single day lists its counted sessions (timed by start, logs
/// last); `interval: month` gives calendar months clipped to the range; a
/// range longer than `stats.table`'s two years reads in windows and still
/// equals its minutes.
#[test]
fn report_series_day_sessions_months_and_long_ranges() {
    let w = world();
    let mut rpc = Session::open(&w.harness, NOW);
    let day = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-13","to":"2031-05-13"}),
    );
    assert_eq!(day["periods"].as_array().unwrap().len(), 1);
    assert_eq!(day["minutes"], 160);
    let sessions = day["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "Work and Health do not count here");
    assert_eq!(sessions[0]["start"], "07:00");
    assert_eq!(sessions[0]["minutes"], 40);
    assert_eq!(sessions[0]["project"]["name"], "Quran");
    assert!(sessions[1]["start"].is_null());
    assert_eq!(sessions[1]["minutes"], 120);
    assert_eq!(
        sessions
            .iter()
            .map(|s| s["minutes"].as_i64().unwrap())
            .sum::<i64>(),
        160
    );
    assert_eq!(day["by_hour"][7]["minutes"], 40);
    // Today's day report carries the same minutes and hours per horizon.
    let report = good(&mut rpc, "report.day", json!({"day":"2031-05-13"}));
    let quran = report["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["id"] == json!(w.quran_h))
        .unwrap()
        .clone();
    assert_eq!(quran["minutes"], 160);
    assert_eq!(quran["by_hour"], day["by_hour"]);
    // A month bar without a month goal: its most frequent day colour
    // (12 May yellow, 13 May green, 14 May yellow).
    let month = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":w.quran_h,"from":"2031-05-12","to":"2031-05-31","interval":"month"}),
    );
    assert_eq!(month["periods"].as_array().unwrap().len(), 1);
    assert_eq!(month["periods"][0]["colour"], "yellow");
    assert_eq!(month["periods"][0]["minutes"], 210);

    // An open-ended horizon counting Quran from this week, read two years
    // later.
    let long = add_horizon(&mut rpc, "hl", "Long", "2031-05-01", None);
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"gl","horizon_id":long,"project_id":w.quran,"period":"week","target":120}),
    );
    drop(rpc);
    let mut rpc = Session::open(&w.harness, "2033-06-02T12:00:00+05:00");
    for (n, date) in [
        "2031-11-30",
        "2032-02-29",
        "2032-12-31",
        "2033-01-01",
        "2033-05-31",
    ]
    .iter()
    .enumerate()
    {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("l{n}"),"project_id":w.quran,"date":date,"minutes":15 + n}),
        );
    }
    let months = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":long,"from":"2031-05-12","to":"2033-05-31","interval":"month"}),
    );
    let periods = months["periods"].as_array().unwrap();
    assert_eq!(periods.len(), 25);
    assert_eq!(periods[0]["from"], "2031-05-12");
    assert_eq!(periods[0]["minutes"], 210);
    assert_eq!(periods[0]["to"], "2031-05-31");
    assert_eq!(periods[9]["from"], "2032-02-01");
    assert_eq!(periods[9]["to"], "2032-02-29");
    let mut expected = table(&mut rpc, "2031-05-12", "2032-05-31", &w.quran, "month");
    expected.extend(table(
        &mut rpc,
        "2032-06-01",
        "2033-05-31",
        &w.quran,
        "month",
    ));
    assert_eq!(bars(&months), expected);
    let total: i64 = expected.iter().map(|(_, m)| m.as_i64().unwrap()).sum();
    assert_eq!(months["minutes"], total);
    // Days: every day of the long range; nothing before the goal's week.
    let days = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":long,"from":"2031-05-01","to":"2033-06-02"}),
    );
    assert_eq!(days["periods"].as_array().unwrap().len(), 764);
    assert_eq!(days["minutes"], total);
    assert_eq!(days["sessions"], json!([]));
    // Without a month goal or a day goal, no month bar has a colour.
    assert!(periods.iter().all(|p| p["colour"].is_null()));
}
