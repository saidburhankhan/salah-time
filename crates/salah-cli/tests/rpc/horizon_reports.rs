//! Horizon stage 1.2: Day and Week reports (equal to `stats.table`) and
//! settled routine moves keeping their day colours.
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn colour(rpc: &mut Session, date: &str) -> Value {
    good(rpc, "day.get", json!({"date":date}))["horizon"]["colour"].clone()
}

#[test]
fn a_routine_goal_keeps_its_horizon_when_the_routine_moves() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-01T12:00:00+05:00");
    let hz = add_horizon(&mut rpc, "h", "Horizon", "2031-05-01", None);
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
    let routine = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"r","title":"Recite","block":"fajr","repeat":"daily","project_id":quran}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":hz,"item_id":routine,"period":"day","target":30}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    assert_eq!(colour(&mut rpc, "2031-05-02"), "red");
    assert_eq!(colour(&mut rpc, "2031-05-10"), "red");
    let projects = |rpc: &mut Session| {
        good(rpc, "horizon.get", json!({"id":hz}))["horizon"]["projects"][0]["name"].clone()
    };
    assert_eq!(projects(&mut rpc), "Quran");
    good(
        &mut rpc,
        "item.edit",
        json!({"op_id":"move","id":routine,"project_id":work}),
    );
    // The goal belongs to its horizon, not to a project: moving the routine
    // changes neither the colours nor the horizon's stored project list;
    // the goal no longer brings Quran.
    assert_eq!(colour(&mut rpc, "2031-05-02"), "red");
    assert_eq!(colour(&mut rpc, "2031-05-10"), "red");
    assert_eq!(projects(&mut rpc), "Quran");
    assert_eq!(
        good(&mut rpc, "horizon.get", json!({"id":hz}))["horizon"]["projects"][0]["via_goal_ids"],
        json!([])
    );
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
    let hz = add_horizon(&mut rpc, "h", "Horizon", "2031-05-10", None);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":hz,"project_id":quran,"period":"day","floor":15,
               "target":60,"ceiling":150}),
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
    let mut fixtures = Fixtures::default();
    let days = fixtures.check(
        "horizon_colours",
        rpc.request(
            "horizon.colours",
            json!({"from":"2031-05-01","to":"2031-05-31"}),
        ),
    );
    // Day 1 through today; over is green with a flag.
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
            ("2031-05-11", json!("red"), json!(false)),
            ("2031-05-12", json!("yellow"), json!(false)),
            ("2031-05-13", json!("green"), json!(true)),
            ("2031-05-14", json!("red"), json!(false)),
        ]
    );
    // The same colours day.get and report.series read.
    let week = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":hz,"range":"week","anchor":"2031-05-14"}),
    );
    // report.series also says the horizon runs on each of them.
    let strip: Vec<_> = week["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["running"], true, "{d}");
            json!({"date":d["date"],"colour":d["colour"],"over":d["over"]})
        })
        .collect();
    assert_eq!(strip, &days.as_array().unwrap()[2..]);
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
fn day_report_and_week_series_match_fixtures_and_stats_table() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-01T12:00:00+05:00");
    let mut fixtures = Fixtures::default();
    let hz = add_horizon(&mut rpc, "h", "Horizon", "2031-05-01", None);
    let fit = add_horizon(&mut rpc, "h2", "Health", "2031-05-01", None);
    let later = add_horizon(&mut rpc, "h3", "Later", "2031-06-01", None);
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
            json!({"horizon_id":hz,"kind":"growth","project_id":quran,"period":"day",
                   "floor":15,"target":60,"ceiling":150}),
        ),
        (
            "g2",
            json!({"horizon_id":hz,"item_id":routine,"period":"day","floor":10,"target":20}),
        ),
        // Work's goal lives in a horizon that has not begun.
        (
            "g3",
            json!({"horizon_id":later,"project_id":work,"period":"day","target":480}),
        ),
        (
            "g4",
            json!({"horizon_id":hz,"kind":"limit","project_id":killing,"period":"day",
                   "direction":"at_most","target":30,"ceiling":60}),
        ),
        ("g5", json!({"horizon_id":hz,"period":"day","target":120})),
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
            json!({"horizon_id":hz,"project_id":quran,"period":"week","floor":210,
                   "target":420,"ceiling":900}),
        ),
        (
            "w2",
            json!({"horizon_id":fit,"kind":"maintenance","project_id":health,"period":"week",
                   "target":210}),
        ),
        ("w3", json!({"horizon_id":hz,"period":"week","target":600})),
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
    assert_eq!(day["horizon"]["horizons"][0]["day"], 14);
    let names: Vec<_> = day["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["name"].as_str().unwrap(),
                h["running"].clone(),
                h["goals"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("Horizon", json!(true), 4),
            ("Health", json!(true), 0),
            ("Later", json!(false), 1)
        ]
    );
    let main = &day["horizons"][0];
    let project_goal = main["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["project_id"] == quran)
        .unwrap();
    assert_eq!(
        project_goal["progress"]["value"],
        json!(table_minutes(&mut rpc, "2031-05-14", "2031-05-14", &quran).as_f64())
    );
    assert_eq!(project_goal["progress"]["value"], 55.0);
    assert_eq!(project_goal["progress"]["state"], "yellow");
    assert_eq!(project_goal["kind"], "growth");
    assert_eq!(main["colour"], "yellow");
    // The not-yet-begun horizon's red Work goal leaves the day yellow.
    assert_eq!(day["horizon"]["colour"], "yellow");
    assert!(day["horizons"][2]["colour"].is_null());
    let stats = good(
        &mut rpc,
        "stats.get",
        json!({"from":"2031-05-14","to":"2031-05-14"}),
    );
    assert_eq!(day["all_work_minutes"], stats["totals"]["all_work_minutes"]);
    assert_eq!(day["all_work_minutes"], 175);
    let all_work = main["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["scope"]["all_work"] == true)
        .unwrap();
    assert_eq!(all_work["progress"]["value"], 175.0);

    // Each horizon's week through report.series: its week goals and own day colours.
    let week = |rpc: &mut Session, id: &str| {
        good(
            rpc,
            "report.series",
            json!({"horizon_id":id,"range":"week","anchor":"2031-05-14"}),
        )
    };
    let weekly = |r: &Value| -> Vec<Value> {
        r["goals"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["period"] == "week")
            .cloned()
            .collect()
    };
    let main_week = week(&mut rpc, &hz);
    assert_eq!(main_week["range"]["from"], "2031-05-12");
    let days = main_week["days"].as_array().unwrap();
    assert_eq!(days.len(), 3, "Monday to today");
    assert_eq!(days.iter().filter(|d| d["colour"] == "yellow").count(), 1);
    let q = &weekly(&main_week)[0]["periods"][0];
    assert_eq!(
        q["value"],
        json!(table_minutes(&mut rpc, "2031-05-12", "2031-05-18", &quran).as_f64())
    );
    assert_eq!(q["value"], 135.0);
    assert_eq!(q["state"], "red");
    let health_week = week(&mut rpc, &fit);
    assert_eq!(weekly(&health_week)[0]["periods"][0]["value"], 30.0);
    // Health has no day goals: its days have no colour.
    let days = health_week["days"].as_array().unwrap();
    assert_eq!(days.len(), 3);
    assert!(days.iter().all(|d| d["colour"].is_null()));

    let review = good(&mut rpc, "review.get", json!({"week":"2031-05-12"}));
    let goals = review["summary"]["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 8);
    assert!(goals.iter().all(|g| g["progress"]["state"].is_string()));
    assert!(goals.iter().all(|g| g["horizon_name"].is_string()));

    // Before the horizon's Day 1 the day report is not available.
    let early = Harness::new();
    let mut fresh = Session::open(&early, NOW);
    add_horizon(&mut fresh, "h", "Horizon", "2031-05-10", None);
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
