//! Item 8: the Reports page's horizon cards (`report.horizons`) and one
//! horizon's charts (`report.series`), whose minutes equal `stats.table`.
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

struct World {
    harness: Harness,
    quran_h: String,
    health_h: String,
    quran: String,
}

fn world() -> World {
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
        .map(|p| (p["from"].clone(), p["minutes"].clone()))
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
    assert!(day(20)["target"].is_null(), "no goal period read yet");
    assert_eq!(days["days"].as_array().unwrap().len(), 14);
    assert_eq!(days["goals"].as_array().unwrap().len(), 2);
    assert_eq!(days["checkpoints"][0]["checkpoint"], 50);
    // Week bars take the week goal's state: 210 of 280 is red.
    assert_eq!(weeks["periods"][2]["from"], "2031-05-12");
    assert_eq!(weeks["periods"][2]["minutes"], 210);
    assert_eq!(weeks["periods"][2]["colour"], "red");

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
        json!({"horizon_id":w.quran_h,"from":"2031-05-01","to":"2033-05-31"}),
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
        json!({"horizon_id":w.quran_h,"from":"2031-05-01","to":"2031-05-31","interval":"month"}),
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
