//! Horizon stages 1.2 and 1.3: Day and Week reports (equal to `stats.table`),
//! excused days, and settled routine moves keeping their day colours.
use super::{
    Fixtures, Harness, NOW, Session,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn colour(rpc: &mut Session, date: &str) -> Value {
    good(rpc, "day.get", json!({"date":date}))["horizon"]["colour"].clone()
}

#[test]
fn moving_a_routine_recolours_only_days_inside_the_settle_buffer() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-01"}),
    );
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let work = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"w","name":"Work"}),
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j","project_id":quran,"kind":"growth"}),
    );
    let routine = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"r","title":"Recite","block":"fajr","repeat":"daily","project_id":quran}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","item_id":routine,"period":"day","target":30}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    assert_eq!(colour(&mut rpc, "2031-05-02"), "red");
    assert_eq!(colour(&mut rpc, "2031-05-10"), "red");
    good(
        &mut rpc,
        "item.edit",
        json!({"op_id":"move","id":routine,"project_id":work}),
    );
    // 05-02 settled before the move (05-14 − 7 days): it keeps the routine's
    // project that day. 05-10 is inside the buffer and follows the move.
    assert_eq!(colour(&mut rpc, "2031-05-02"), "red");
    assert!(colour(&mut rpc, "2031-05-10").is_null());
    assert!(colour(&mut rpc, "2031-05-14").is_null());
}

fn streak(rpc: &mut Session) -> Value {
    good(rpc, "status.get", json!({}))["streak"].clone()
}

#[test]
fn an_excused_day_is_neutral_keeps_the_streak_and_scales_week_goals() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-10T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-10"}),
    );
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j","project_id":quran,"kind":"growth","length_days":1000}),
    );
    let daily = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g","project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
    );
    for (day, minutes) in [
        ("2031-05-10", 60),
        ("2031-05-11", 10),
        ("2031-05-12", 30),
        ("2031-05-13", 70),
    ] {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("s{day}"),"project_id":quran,"date":day,"minutes":minutes}),
        );
    }
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    let weekly = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"w","project_id":quran,"period":"week","floor":210,"target":420,"ceiling":840}),
    );
    assert_eq!(streak(&mut rpc), 2);
    assert_eq!(colour(&mut rpc, "2031-05-11"), "red");
    let mut fixtures = Fixtures::with_ids(&[&quran, &daily, &weekly]);
    let excused = fixtures.check(
        "day_excuse",
        rpc.request(
            "day.excuse",
            json!({"op_id":"x1","day":"2031-05-11","reason":"sick","note":"Fever"}),
        ),
    );
    assert_eq!(excused["changed"]["excused_days"][0]["reason"], "sick");
    // Red turns neutral and the streak walks past it.
    assert_eq!(streak(&mut rpc), 3);
    let day = good(&mut rpc, "day.get", json!({"date":"2031-05-11"}));
    assert!(day["horizon"]["colour"].is_null());
    assert_eq!(day["horizon"]["excused"], true);
    assert_eq!(day["excused"]["note"], "Fever");
    let history = good(
        &mut rpc,
        "goals.history",
        json!({"id":daily,"from":"2031-05-11","to":"2031-05-11"}),
    );
    assert_eq!(history[0]["state"], "paused");
    assert_eq!(history[0]["excused_days"], 1);
    // Work done that day still counts.
    let table = good(
        &mut rpc,
        "stats.table",
        json!({"from":"2031-05-11","to":"2031-05-11","group":"day"}),
    );
    assert_eq!(table["totals"]["minutes"], 10);
    // Re-excusing edits the same row; a stale version conflicts.
    let edited = good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x2","day":"2031-05-11","reason":"travel","expected_version":1}),
    );
    assert_eq!(edited["changed"]["excused_days"][0]["version"], 2);
    assert!(edited["changed"]["excused_days"][0]["note"].is_null());
    bad(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x3","day":"2031-05-11","reason":"other","expected_version":1}),
        "conflict",
        None,
    );
    bad(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x4","reason":"lazy"}),
        "validation",
        None,
    );

    // A week goal of 420 with two excused days scales to 300 (5/7).
    good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x5","day":"2031-05-12","reason":"travel"}),
    );
    good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x6","day":"2031-05-13","reason":"travel"}),
    );
    let week = good(&mut rpc, "goals.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == weekly)
        .unwrap()
        .clone();
    assert_eq!(
        (
            &week["floor"],
            &week["target"],
            &week["ceiling"],
            &week["excused_days"]
        ),
        (&json!(150.0), &json!(300.0), &json!(600.0), &json!(2))
    );
    assert_eq!(week["progress"]["value"], 100.0);
    assert_eq!(week["progress"]["state"], "red");
    // A fully excused week is paused.
    for day in [
        "2031-05-14",
        "2031-05-15",
        "2031-05-16",
        "2031-05-17",
        "2031-05-18",
    ] {
        good(
            &mut rpc,
            "day.excuse",
            json!({"op_id":format!("x{day}"),"day":day,"reason":"travel"}),
        );
    }
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["excused"]["day"], "2031-05-14");
    let week = good(&mut rpc, "goals.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == weekly)
        .unwrap()
        .clone();
    assert_eq!(week["progress"]["state"], "paused");

    let removed = fixtures.check(
        "day_unexcuse",
        rpc.request("day.unexcuse", json!({"op_id":"u1","day":"2031-05-11"})),
    );
    assert_eq!(removed["changed"]["deleted"].as_array().unwrap().len(), 1);
    assert_eq!(colour(&mut rpc, "2031-05-11"), "red");
    bad(
        &mut rpc,
        "day.unexcuse",
        json!({"op_id":"u2","day":"2031-05-11"}),
        "not_found",
        None,
    );
}

#[test]
fn an_excused_day_never_scales_an_average_metric_goal() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let study = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"p","name":"Study"}),
    );
    let focus = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g","metric_id":"focus","period":"week","target":3.2}),
    );
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"s","project_id":study,"minutes":30,"values":{"focus":3}}),
    );
    let read = |rpc: &mut Session| {
        good(rpc, "goals.list", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == focus)
            .unwrap()
            .clone()
    };
    assert_eq!(read(&mut rpc)["progress"]["state"], "red");
    good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x","day":"2031-05-13","reason":"sick"}),
    );
    // An average is not a share of the week: 3.2 stays 3.2 and 3 stays red.
    let week = read(&mut rpc);
    assert_eq!(week["excused_days"], 1);
    assert_eq!(week["target"], 3.2);
    assert_eq!(week["progress"]["state"], "red");
}

#[test]
fn horizon_colours_lists_each_day_from_day_one_through_today() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-10T12:00:00+05:00");
    // Without a horizon there is nothing to colour.
    assert_eq!(
        good(
            &mut rpc,
            "horizon.colours",
            json!({"from":"2031-05-01","to":"2031-05-31"})
        ),
        json!([])
    );
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-10"}),
    );
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j","project_id":quran,"kind":"growth"}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
    );
    for (day, minutes) in [
        ("2031-05-10", 60),
        ("2031-05-11", 10),
        ("2031-05-12", 30),
        ("2031-05-13", 160),
    ] {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("s{day}"),"project_id":quran,"date":day,"minutes":minutes}),
        );
    }
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x","day":"2031-05-11","reason":"sick"}),
    );
    let mut fixtures = Fixtures::default();
    let days = fixtures.check(
        "horizon_colours",
        rpc.request(
            "horizon.colours",
            json!({"from":"2031-05-01","to":"2031-05-31"}),
        ),
    );
    // Day 1 through today; the excused day is neutral, over is green with a flag.
    let marks: Vec<_> = days
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["date"].as_str().unwrap(),
                d["colour"].clone(),
                d["over"].clone(),
            )
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("2031-05-10", json!("green"), json!(false)),
            ("2031-05-11", Value::Null, json!(false)),
            ("2031-05-12", json!("yellow"), json!(false)),
            ("2031-05-13", json!("green"), json!(true)),
            ("2031-05-14", json!("red"), json!(false)),
        ]
    );
    assert_eq!(days[1]["excused"], true);
    assert_eq!(days[4]["day"], 5);
    // The same colours day.get and report.week read.
    let week = good(&mut rpc, "report.week", json!({"week":"2031-05-14"}));
    assert_eq!(
        week["days"].as_array().unwrap(),
        &days.as_array().unwrap()[2..]
    );
    assert_eq!(colour(&mut rpc, "2031-05-12"), "yellow");
    // A range after today is empty; a reversed or too long one is refused.
    assert_eq!(
        good(
            &mut rpc,
            "horizon.colours",
            json!({"from":"2031-06-01","to":"2031-06-30"})
        ),
        json!([])
    );
    for params in [
        json!({"from":"2031-05-14","to":"2031-05-13"}),
        json!({"from":"2030-04-01","to":"2031-05-14"}),
        json!({"from":"2031-5-1","to":"2031-05-14"}),
        json!({"from":"2031-05-01"}),
    ] {
        bad(&mut rpc, "horizon.colours", params, "validation", None);
    }
}

/// Each project row of `stats.table` over `from..=to`, by id.
pub(super) fn table_minutes(rpc: &mut Session, from: &str, to: &str, project: &str) -> Value {
    let table = good(
        rpc,
        "stats.table",
        json!({"from":from,"to":to,"group":"project"}),
    );
    table["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == project)
        .map_or(json!(0), |r| r["minutes"].clone())
}

#[test]
fn day_and_week_reports_match_fixtures_and_stats_table() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-01T12:00:00+05:00");
    let mut fixtures = Fixtures::default();
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-01"}),
    );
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
        json!({"op_id":"he","name":"Health","color":"#2e7d32"}),
    );
    let work = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"w","name":"Work","color":"#888888"}),
    );
    let killing = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"k","name":"KillingTime","color":"#aa3333","in_all_work":false}),
    );
    for (op, project, kind) in [
        ("j1", &quran, "growth"),
        ("j2", &health, "maintenance"),
        ("j3", &killing, "limit"),
    ] {
        good(
            &mut rpc,
            "project.join",
            json!({"op_id":op,"project_id":project,"kind":kind}),
        );
    }
    let routine = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"r","title":"Quran after Fajr","block":"fajr","repeat":"daily",
               "project_id":quran}),
    );
    for (op, params) in [
        (
            "g1",
            json!({"project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
        ),
        (
            "g2",
            json!({"item_id":routine,"period":"day","floor":10,"target":20}),
        ),
        ("g3", json!({"project_id":work,"period":"day","target":480})),
        (
            "g4",
            json!({"project_id":killing,"period":"day","direction":"at_most","target":30,"ceiling":60}),
        ),
        ("g5", json!({"period":"day","target":120})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "goal.add", params);
    }
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    for (op, params) in [
        (
            "w1",
            json!({"project_id":quran,"period":"week","floor":210,"target":420,"ceiling":900}),
        ),
        (
            "w2",
            json!({"project_id":health,"period":"week","target":210}),
        ),
        ("w3", json!({"period":"week","target":600})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "goal.add", params);
    }
    let task = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"t","title":"Read tafsir","block":"dhuhr","project_id":quran,
               "planned_minutes":30,"date":"2031-05-14"}),
    );
    for (op, params) in [
        (
            "s1",
            json!({"item_id":routine,"minutes":25,"values":{"distractions":2}}),
        ),
        ("s2", json!({"item_id":task,"minutes":20})),
        ("s3", json!({"project_id":quran,"minutes":10})),
        ("s4", json!({"project_id":work,"minutes":120})),
        ("s5", json!({"project_id":killing,"minutes":45})),
        (
            "s6",
            json!({"project_id":quran,"date":"2031-05-13","minutes":60}),
        ),
        (
            "s7",
            json!({"project_id":health,"date":"2031-05-13","minutes":30}),
        ),
        (
            "s8",
            json!({"item_id":routine,"date":"2031-05-12","minutes":20}),
        ),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "session.log", params);
    }

    let day = fixtures.check(
        "report_day",
        rpc.request("report.day", json!({"day":"2031-05-14"})),
    );
    assert_eq!(day["available"], true);
    assert_eq!(day["horizon"]["day"], 14);
    let names: Vec<_> = day["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["project"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Quran", "Health", "KillingTime"],
        "Work is not a member"
    );
    for p in day["projects"].as_array().unwrap() {
        let id = p["project"]["id"].as_str().unwrap();
        assert_eq!(
            p["minutes"],
            table_minutes(&mut rpc, "2031-05-14", "2031-05-14", id)
        );
    }
    let q = &day["projects"][0];
    assert_eq!(q["minutes"], 55);
    let project_goal = q["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["project_id"] == quran)
        .unwrap();
    assert_eq!(project_goal["progress"]["value"], 55.0);
    assert_eq!(project_goal["progress"]["state"], "yellow");
    assert_eq!(q["routines"][0]["planned_minutes"], 20);
    assert_eq!(q["routines"][0]["minutes"], 25);
    assert_eq!(q["tasks"][0]["planned_minutes"], 30);
    assert_eq!(q["planned_minutes"], 50);
    assert_eq!(day["projects"][2]["colour"], "yellow");
    let stats = good(
        &mut rpc,
        "stats.get",
        json!({"from":"2031-05-14","to":"2031-05-14"}),
    );
    assert_eq!(
        day["all_work"]["minutes"],
        stats["totals"]["all_work_minutes"]
    );
    assert_eq!(day["all_work"]["minutes"], 175);
    assert_eq!(day["all_work"]["goals"][0]["progress"]["value"], 175.0);

    let week = fixtures.check(
        "report_week",
        rpc.request("report.week", json!({"week":"2031-05-14"})),
    );
    assert_eq!(week["week"], "2031-05-12");
    assert_eq!(week["available"], true);
    assert_eq!(week["days"].as_array().unwrap().len(), 3, "Monday to today");
    for p in week["projects"].as_array().unwrap() {
        let id = p["project"]["id"].as_str().unwrap();
        assert_eq!(
            p["minutes"],
            table_minutes(&mut rpc, "2031-05-12", "2031-05-18", id)
        );
        for g in p["goals"].as_array().unwrap() {
            assert_eq!(
                g["progress"]["value"],
                json!(p["minutes"].as_f64().unwrap())
            );
        }
    }
    let q = &week["projects"][0];
    assert_eq!(q["minutes"], 135);
    assert_eq!(q["goals"][0]["progress"]["state"], "red");
    assert_eq!(q["distractions_per_hour"], 120.0 / 135.0);
    // The routine planned 20 a day for the 7 days, plus the one task.
    assert_eq!(q["planned_minutes"], 7 * 20 + 30);

    let review = good(&mut rpc, "review.get", json!({"week":"2031-05-12"}));
    let goals = review["summary"]["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 8);
    assert!(goals.iter().all(|g| g["progress"]["state"].is_string()));

    // A horizon still in its first week: the week report is not offered yet.
    good(
        &mut rpc,
        "project.leave",
        json!({"op_id":"l","project_id":health}),
    );
    let early = Harness::new();
    let mut fresh = Session::open(&early, NOW);
    good(
        &mut fresh,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-10"}),
    );
    let week = good(&mut fresh, "report.week", json!({}));
    assert_eq!(week["available"], false);
    let day = good(&mut fresh, "report.day", json!({"day":"2031-05-09"}));
    assert_eq!(day["available"], false);
    bad(
        &mut fresh,
        "report.day",
        json!({"day":"2031-5-9"}),
        "validation",
        Some("day"),
    );
}
