//! Horizons: create, list, show, edit, end and delete; the goals they
//! contain and the projects derived from them; status with every horizon's
//! Day N and the nearest checkpoint; the day colour and the streak.
use super::{
    Fixtures, Harness, NOW, Session,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

/// Adds a horizon and returns its id (`length`: `None` is open-ended).
pub(super) fn add_horizon(
    rpc: &mut Session,
    op: &str,
    name: &str,
    start: &str,
    length: Option<u32>,
) -> String {
    added(
        rpc,
        "horizon.add",
        "horizons",
        json!({"op_id":op,"name":name,"start_day":start,"length_days":length}),
    )
}

fn dates(checkpoints: &Value) -> Vec<(u64, String)> {
    checkpoints
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["checkpoint"].as_u64().unwrap(),
                c["date"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn horizon_crud_goals_and_status_match_fixtures() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let mut fixtures = Fixtures::default();
    let mut check = |rpc: &mut Session, name: &str, method: &str, params| {
        let response = rpc.request(method, params);
        fixtures.check(name, response)
    };
    check(&mut rpc, "horizon_list_empty", "horizon.list", json!({}));
    let empty = good(&mut rpc, "status.get", json!({}));
    assert_eq!(empty["horizons"], json!([]));
    assert!(empty["next_checkpoint"].is_null());
    let added_h = check(
        &mut rpc,
        "horizon_add",
        "horizon.add",
        json!({"op_id":"h1","name":"Quran 1000","start_day":"2031-06-01","length_days":40,
               "outcome":"Read a juz a week"}),
    );
    let quran_h = added_h["changed"]["horizons"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(added_h["changed"]["horizons"][0]["checkpoint_every"], 100);
    for (op, params, field) in [
        ("b1", json!({"name":"","start_day":"2031-06-01"}), "name"),
        (
            "b2",
            json!({"name":"X","start_day":"2031-06-01","checkpoint_every":3}),
            "checkpoint_every",
        ),
        (
            "b3",
            json!({"name":"X","start_day":"2031-06-01","length_days":0}),
            "length_days",
        ),
        (
            "b4",
            json!({"name":"X","start_day":"2031-06-01","length_days":10,"open":true}),
            "length_days",
        ),
        (
            "b5",
            json!({"name":"X","start_day":"2031-06-01","block_days":400}),
            "block_days",
        ),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        bad(&mut rpc, "horizon.add", params, "validation", Some(field));
    }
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
    // A goal is created inside its horizon; there is no goal without one.
    let missing = rpc.send(
        "goal.add",
        json!({"op_id":"g0","project_id":quran,"period":"day","target":60}),
    );
    assert!(missing.get("error").is_some(), "{missing}");
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g00","horizon_id":"nope","project_id":quran,"period":"day","target":60}),
        "not_found",
        None,
    );
    let goal = check(
        &mut rpc,
        "goal_add_in_horizon",
        "goal.add",
        json!({"op_id":"g1","horizon_id":quran_h,"kind":"growth","project_id":quran,
               "period":"day","floor":15,"target":60,"ceiling":150}),
    );
    let quran_goal = goal["changed"]["goals"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(goal["changed"]["goals"][0]["horizon_id"], quran_h.as_str());
    assert_eq!(goal["changed"]["goals"][0]["horizon_name"], "Quran 1000");
    assert_eq!(goal["changed"]["goals"][0]["kind"], "growth");
    // The goal's project was not on the horizon: it joins it (version 2).
    assert_eq!(goal["changed"]["horizons"][0]["id"], quran_h.as_str());
    assert_eq!(goal["changed"]["horizons"][0]["version"], 2);
    // Every field stays editable.
    let edited = check(
        &mut rpc,
        "horizon_edit",
        "horizon.edit",
        json!({"op_id":"e1","id":quran_h,"start_day":"2031-05-01","length_days":250,
               "outcome":null,"name":"Quran","expected_version":2}),
    );
    assert_eq!(edited["changed"]["horizons"][0]["version"], 3);
    assert_eq!(edited["changed"]["goals"], json!([]));
    bad(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"e2","id":quran_h,"name":"Q","expected_version":1}),
        "conflict",
        None,
    );
    // Work's goal lives in a horizon that has not begun: it does not colour
    // the day.
    let later_h = add_horizon(&mut rpc, "h2", "Later", "2031-07-01", None);
    let work_goal = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g2","horizon_id":later_h,"project_id":work,"period":"day","target":480}),
    );
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"s1","project_id":quran,"minutes":30}),
    );
    let overview = check(
        &mut rpc,
        "horizon_get",
        "horizon.get",
        json!({"id":quran_h}),
    );
    assert_eq!(overview["horizon"]["day"], 14);
    assert_eq!(overview["horizon"]["ends_on"], "2032-01-05");
    assert_eq!(overview["horizon"]["goal_count"], 1);
    assert_eq!(
        overview["horizon"]["projects"],
        json!([{"id":quran,"name":"Quran","color":overview["horizon"]["projects"][0]["color"],
                "position":0,"via_goal_ids":[quran_goal]}])
    );
    assert_eq!(ids(&overview["goals"]), std::slice::from_ref(&quran_goal));
    assert_eq!(
        dates(&overview["checkpoints"]),
        [
            (100, "2031-08-08".into()),
            (200, "2031-11-16".into()),
            (250, "2032-01-05".into())
        ]
    );
    let list = check(&mut rpc, "horizon_list", "horizon.list", json!({}));
    assert_eq!(list[0]["next_checkpoint"]["days_left"], 86);
    assert_eq!(list[1]["projects"][0]["name"], "Work");
    let status = check(&mut rpc, "status_horizon", "status.get", json!({}));
    assert_eq!(status["day_colour"], "yellow");
    assert_eq!(status["horizons"][0]["day"], 14);
    assert_eq!(status["next_checkpoint"]["horizon_name"], "Quran");
    assert_eq!(status["next_checkpoint"]["days_left"], 86);
    // The same rule may exist in two horizons, but only once in each.
    let twin = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g3","horizon_id":later_h,"project_id":quran,"period":"day","target":60}),
    );
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g4","horizon_id":later_h,"project_id":quran,"period":"day","target":45}),
        "validation",
        Some("scope"),
    );
    // Ending a horizon ends its goals on the same day; reopening does not
    // bring them back.
    let ended = check(
        &mut rpc,
        "horizon_end",
        "horizon.end",
        json!({"op_id":"x1","id":quran_h,"ended_on":"2031-05-14"}),
    );
    assert_eq!(ended["changed"]["horizons"][0]["ended_on"], "2031-05-14");
    assert_eq!(ended["changed"]["goals"][0]["id"], quran_goal.as_str());
    assert_eq!(ended["changed"]["goals"][0]["ends_on"], "2031-05-14");
    bad(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"x2","id":quran_h}),
        "validation",
        Some("id"),
    );
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g5","horizon_id":quran_h,"period":"week","target":60}),
        "validation",
        Some("horizon_id"),
    );
    assert_eq!(
        ids(&good(&mut rpc, "horizon.list", json!({}))),
        std::slice::from_ref(&later_h)
    );
    let reopened = good(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"e3","id":quran_h,"ended_on":null}),
    );
    assert!(reopened["changed"]["horizons"][0]["ended_on"].is_null());
    // Its goal still ends today: tomorrow it no longer counts.
    assert_eq!(
        good(&mut rpc, "horizon.get", json!({"id":quran_h}))["goals"][0]["ends_on"],
        "2031-05-14"
    );
    let all = good(
        &mut rpc,
        "horizon.get",
        json!({"id":quran_h,"include_ended":true}),
    );
    assert_eq!(all["goals"][0]["ends_on"], "2031-05-14");
    // Deleting a horizon deletes its goals and nothing else.
    let later = good(&mut rpc, "horizon.get", json!({"id":later_h}));
    assert_eq!(later["horizon"]["goal_count"], 2);
    let removed = check(
        &mut rpc,
        "horizon_remove",
        "horizon.remove",
        json!({"op_id":"d1","id":later_h}),
    );
    let mut deleted = removed["changed"]["deleted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    deleted.sort();
    let mut expected = vec![later_h.clone(), work_goal, twin];
    expected.sort();
    assert_eq!(deleted, expected);
    bad(
        &mut rpc,
        "horizon.get",
        json!({"id":later_h}),
        "not_found",
        None,
    );
    assert_eq!(
        ids(&good(&mut rpc, "goals.list", json!({"include_ended":true}))),
        [quran_goal]
    );
    assert_eq!(
        good(&mut rpc, "projects.list", json!({}))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        super::sqlite(&h, "SELECT COUNT(*) FROM sessions WHERE deleted_at IS NULL").trim(),
        "1"
    );
    // Attachments, the single horizon, excuses and the CLI-only reports are gone.
    for method in [
        "report.week",
        "report.month",
        "report.block",
        "report.horizon",
        "project.join",
        "project.membership_edit",
        "project.leave",
        "project.membership_remove",
        "horizon.set",
        "day.excuse",
        "day.unexcuse",
    ] {
        let response = rpc.request(method, json!({"op_id":"gone"}));
        assert_eq!(response["error"]["code"], -32601, "{method}: {response}");
    }
}

#[test]
fn a_horizon_that_has_not_begun_counts_down() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    good(
        &mut rpc,
        "horizon.add",
        json!({"op_id":"h","name":"Health","start_day":"2031-06-01","block_days":7}),
    );
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["starts_in"], 18);
    assert!(status["horizons"][0]["day"].is_null());
    assert_eq!(status["next_checkpoint"]["date"], "2031-09-08");
    assert_eq!(status["horizons"][0]["goal_count"], 0);
    assert_eq!(status["horizons"][0]["projects"], json!([]));
}

#[test]
fn red_breaks_the_streak_and_today_never_does() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-10T12:00:00+05:00");
    let long = add_horizon(&mut rpc, "h", "Quran 1000", "2031-05-10", Some(1000));
    let sprint = add_horizon(&mut rpc, "h2", "Challenge", "2031-05-10", Some(4));
    let future = add_horizon(&mut rpc, "h3", "Future", "2031-06-01", None);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    // Each horizon has its own Quran goal; both count, each once.
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":long,"project_id":quran,"period":"day",
               "floor":15,"target":60,"ceiling":150}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g2","horizon_id":sprint,"project_id":quran,"period":"day",
               "floor":5,"target":20}),
    );
    // A goal of a horizon that has not begun never colours a day.
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g3","horizon_id":future,"project_id":quran,"period":"day",
               "target":600}),
    );
    // 05-10 green, 05-11 red, 05-12 yellow, 05-13 green; today 05-14 has nothing yet.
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
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["day_colour"], "red");
    assert_eq!(status["streak"], 2, "today's red does not break it yet");
    // Both checkpoints of the 4-day horizon (halfway and final) wait for review.
    let detail = good(&mut rpc, "horizon.get", json!({"id":sprint}));
    let due: Vec<_> = detail["due"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["checkpoint"].clone(),
                d["date"].clone(),
                d["final"].clone(),
            )
        })
        .collect();
    assert_eq!(
        due,
        [
            (json!(2), json!("2031-05-11"), json!(false)),
            (json!(4), json!("2031-05-13"), json!(true))
        ]
    );
    assert_eq!(status["checkpoints_due"], 2);
    let day = good(&mut rpc, "day.get", json!({"date":"2031-05-11"}));
    assert_eq!(day["horizon"]["colour"], "red");
    assert_eq!(day["horizon"]["horizons"][0]["day"], 2);
    assert_eq!(day["horizon"]["horizons"][1]["name"], "Challenge");
    // 05-12 is yellow by the long horizon's goal although the sprint's goal is
    // green: the worst state over both.
    let colours = good(
        &mut rpc,
        "horizon.colours",
        json!({"from":"2031-05-12","to":"2031-05-12"}),
    );
    assert_eq!(colours[0]["colour"], "yellow");
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"today","project_id":quran,"minutes":160}),
    );
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(
        (
            &status["day_colour"],
            &status["day_over"],
            &status["streak"]
        ),
        (&json!("green"), &json!(true), &json!(3))
    );
    // Ending the long horizon leaves only the sprint's goal on its days.
    good(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"end","id":long,"ended_on":"2031-05-11"}),
    );
    let colours = good(
        &mut rpc,
        "horizon.colours",
        json!({"from":"2031-05-11","to":"2031-05-12"}),
    );
    assert_eq!(colours[0]["colour"], "red");
    assert_eq!(colours[1]["colour"], "green");
}

#[test]
fn horizon_reorder_sets_every_position_in_one_write() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let a = add_horizon(&mut rpc, "a", "A", "2031-05-01", None);
    let b = add_horizon(&mut rpc, "b", "B", "2031-05-01", Some(30));
    let c = add_horizon(&mut rpc, "c", "C", "2031-05-01", None);
    let mut fixtures = Fixtures::with_ids(&[&a, &b, &c]);
    // C first, then A; B (not listed) follows: all three move.
    let reordered = fixtures.check(
        "horizon_reorder",
        rpc.request("horizon.reorder", json!({"op_id":"r1","ids":[c, a]})),
    );
    let written: Vec<_> = reordered["changed"]["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["name"].clone(),
                h["position"].clone(),
                h["version"].clone(),
            )
        })
        .collect();
    assert_eq!(
        written,
        [
            (json!("C"), json!(0), json!(2)),
            (json!("A"), json!(1), json!(2)),
            (json!("B"), json!(2), json!(2)),
        ]
    );
    let names: Vec<_> = good(&mut rpc, "horizon.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["name"].clone())
        .collect();
    assert_eq!(names, [json!("C"), json!("A"), json!("B")]);
    // The same op_id replays; an unchanged order writes nothing.
    let replay = good(
        &mut rpc,
        "horizon.reorder",
        json!({"op_id":"r1","ids":[c, a]}),
    );
    assert_eq!(replay["revision"], reordered["revision"]);
    let same = good(
        &mut rpc,
        "horizon.reorder",
        json!({"op_id":"r2","ids":[c, a, b]}),
    );
    assert_eq!(same["changed"]["horizons"], json!([]));
    bad(
        &mut rpc,
        "horizon.reorder",
        json!({"op_id":"r3","ids":[a, a]}),
        "validation",
        Some("ids"),
    );
    bad(
        &mut rpc,
        "horizon.reorder",
        json!({"op_id":"r4","ids":[]}),
        "validation",
        Some("ids"),
    );
    bad(
        &mut rpc,
        "horizon.reorder",
        json!({"op_id":"r5","ids":["nope"]}),
        "not_found",
        None,
    );
    // Nothing was half-written by the failures.
    let names: Vec<_> = good(&mut rpc, "horizon.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["name"].clone())
        .collect();
    assert_eq!(names, [json!("C"), json!("A"), json!("B")]);
}
