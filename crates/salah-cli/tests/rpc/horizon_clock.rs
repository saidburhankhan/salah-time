//! Horizon slice 1.1b: the horizon clock, project membership with computed
//! checkpoints, the day colour and the streak.
use super::{
    Fixtures, Harness, NOW, Session,
    phase2::{added, bad, good},
    sqlite,
};
use serde_json::json;

#[test]
fn horizon_membership_and_status_match_fixtures() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let mut fixtures = Fixtures::default();
    let mut check = |rpc: &mut Session, name: &str, method: &str, params| {
        let response = rpc.request(method, params);
        fixtures.check(name, response)
    };
    check(&mut rpc, "horizon_get_empty", "horizon.get", json!({}));
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"early","project_id":"x","kind":"growth"}),
        "validation",
        Some("horizon"),
    );
    let set = check(
        &mut rpc,
        "horizon_set",
        "horizon.set",
        json!({"op_id":"h1","start_day":"2031-06-01"}),
    );
    assert_eq!(set["changed"]["horizons"][0]["version"], 1);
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
    let joined = check(
        &mut rpc,
        "project_join",
        "project.join",
        json!({"op_id":"j1","project_id":quran,"kind":"growth","length_days":40,
               "outcome":"Read a juz a week"}),
    );
    assert_eq!(
        joined["changed"]["memberships"][0]["joined_on"],
        "2031-06-01"
    );
    // Before Day 1 the start may move; members that joined on it move along.
    let moved = check(
        &mut rpc,
        "horizon_set_moved",
        "horizon.set",
        json!({"op_id":"h2","start_day":"2031-05-01","expected_version":1}),
    );
    assert_eq!(
        moved["changed"]["memberships"][0]["joined_on"],
        "2031-05-01"
    );
    bad(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h3","start_day":"2031-05-02"}),
        "validation",
        Some("start_day"),
    );
    bad(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h4","block_days":7}),
        "validation",
        Some("block_days"),
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","project_id":quran,"kind":"growth"}),
        "validation",
        Some("project_id"),
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j3","project_id":work,"kind":"growth","checkpoint_every":3}),
        "validation",
        Some("checkpoint_every"),
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j4","project_id":work,"kind":"growth","length_days":0}),
        "validation",
        Some("length_days"),
    );
    check(
        &mut rpc,
        "project_membership_edit",
        "project.membership_edit",
        json!({"op_id":"e1","project_id":quran,"length_days":250,"kind":"maintenance",
               "outcome":null,"expected_version":2}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g1","project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g2","project_id":work,"period":"day","target":480}),
    );
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"s1","project_id":quran,"minutes":30}),
    );
    let overview = check(&mut rpc, "horizon_get", "horizon.get", json!({}));
    assert_eq!(overview["horizon"]["day"], 14);
    let member = &overview["members"][0];
    assert_eq!(member["goal_day"], 14);
    let days: Vec<_> = member["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["goal_day"].as_u64().unwrap(), c["date"].as_str().unwrap()))
        .collect();
    assert_eq!(
        days,
        [
            (100, "2031-08-08"),
            (200, "2031-11-16"),
            (250, "2032-01-05")
        ]
    );
    let status = check(&mut rpc, "status_horizon", "status.get", json!({}));
    assert_eq!(status["day_colour"], "yellow");
    assert_eq!(status["horizon"]["next_checkpoint"]["days_left"], 86);
    check(
        &mut rpc,
        "project_leave",
        "project.leave",
        json!({"op_id":"l1","project_id":quran}),
    );
    let status = good(&mut rpc, "status.get", json!({}));
    // Work never joined: its red day goal does not colour the day.
    assert!(status["day_colour"].is_null());
    assert!(status["horizon"]["next_checkpoint"].is_null());
    let left = good(&mut rpc, "horizon.get", json!({"include_left":true}));
    assert_eq!(left["members"][0]["left_on"], "2031-05-13");
    assert!(
        good(&mut rpc, "horizon.get", json!({}))["members"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_span_that_has_not_begun_is_removed_when_it_leaves() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-06-01","block_days":7}),
    );
    let p = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"p","name":"Health"}),
    );
    let span = good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j","project_id":p,"kind":"maintenance"}),
    )["changed"]["memberships"][0]["id"]
        .clone();
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizon"]["starts_in"], 18);
    assert!(status["horizon"]["day"].is_null());
    assert_eq!(status["horizon"]["next_checkpoint"]["date"], "2031-09-08");
    let left = good(&mut rpc, "project.leave", json!({"op_id":"l","id":span}));
    assert_eq!(left["changed"]["deleted"][0], span);
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","project_id":p,"kind":"maintenance"}),
    );
}

#[test]
fn red_breaks_the_streak_and_an_excused_day_skips_it() {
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
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
    );
    let sprint = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"c","name":"Challenge"}),
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","project_id":sprint,"kind":"growth","length_days":4}),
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
    // Both checkpoints of the 4-day goal (halfway and final) wait for review.
    let due: Vec<_> = good(&mut rpc, "horizon.get", json!({}))["due"]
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
    let day = good(&mut rpc, "day.get", json!({"date":"2031-05-11"}));
    assert_eq!(day["horizon"]["colour"], "red");
    assert_eq!(day["horizon"]["day"], 2);
    drop(rpc);
    sqlite(
        &h,
        "INSERT INTO excused_days (id, day, reason, created_at, updated_at, version)
         VALUES ('x', '2031-05-11', 'sick', 't', 't', 1);",
    );
    let mut rpc = Session::open(&h, NOW);
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(
        status["streak"], 3,
        "the excused day neither counts nor breaks"
    );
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
        (&json!("green"), &json!(true), &json!(4))
    );
}
