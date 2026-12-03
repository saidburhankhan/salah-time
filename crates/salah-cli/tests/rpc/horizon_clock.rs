//! Horizons: create, list, show, edit, end and delete; projects attached to
//! them; status with every horizon's Day N and the nearest checkpoint; the
//! day colour and the streak.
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

#[test]
fn horizon_crud_attachments_and_status_match_fixtures() {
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
    let added = check(
        &mut rpc,
        "horizon_add",
        "horizon.add",
        json!({"op_id":"h1","name":"Quran 1000","start_day":"2031-06-01","length_days":40,
               "outcome":"Read a juz a week"}),
    );
    let quran_h = added["changed"]["horizons"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(added["changed"]["horizons"][0]["checkpoint_every"], 100);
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
    let quran = super::phase2::added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let work = super::phase2::added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"w","name":"Work"}),
    );
    let joined = check(
        &mut rpc,
        "project_join",
        "project.join",
        json!({"op_id":"j1","horizon_id":quran_h,"project_id":quran,"kind":"growth"}),
    );
    assert_eq!(
        joined["changed"]["memberships"][0]["joined_on"],
        "2031-06-01"
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","horizon_id":quran_h,"project_id":quran,"kind":"growth"}),
        "validation",
        Some("project_id"),
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j3","horizon_id":quran_h,"project_id":work,"kind":"growth",
               "joined_on":"2031-05-01"}),
        "validation",
        Some("joined_on"),
    );
    bad(
        &mut rpc,
        "project.join",
        json!({"op_id":"j4","horizon_id":"nope","project_id":work,"kind":"growth"}),
        "not_found",
        None,
    );
    // Every field stays editable; spans that joined on Day 1 move with it.
    let edited = check(
        &mut rpc,
        "horizon_edit",
        "horizon.edit",
        json!({"op_id":"e1","id":quran_h,"start_day":"2031-05-01","length_days":250,
               "outcome":null,"name":"Quran","expected_version":1}),
    );
    assert_eq!(
        edited["changed"]["memberships"][0]["joined_on"],
        "2031-05-01"
    );
    assert_eq!(edited["changed"]["horizons"][0]["version"], 2);
    bad(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"e2","id":quran_h,"name":"Q","expected_version":1}),
        "conflict",
        None,
    );
    check(
        &mut rpc,
        "project_membership_edit",
        "project.membership_edit",
        json!({"op_id":"m1","horizon_id":quran_h,"project_id":quran,"kind":"maintenance",
               "expected_version":2}),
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
    let overview = check(
        &mut rpc,
        "horizon_get",
        "horizon.get",
        json!({"id":quran_h}),
    );
    assert_eq!(overview["horizon"]["day"], 14);
    assert_eq!(overview["horizon"]["ends_on"], "2032-01-05");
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
    let status = check(&mut rpc, "status_horizon", "status.get", json!({}));
    assert_eq!(status["day_colour"], "yellow");
    assert_eq!(status["horizons"][0]["day"], 14);
    assert_eq!(status["next_checkpoint"]["horizon_name"], "Quran");
    assert_eq!(status["next_checkpoint"]["days_left"], 86);
    check(
        &mut rpc,
        "project_leave",
        "project.leave",
        json!({"op_id":"l1","horizon_id":quran_h,"project_id":quran}),
    );
    let status = good(&mut rpc, "status.get", json!({}));
    // Work was never attached: its red day goal does not colour the day.
    assert!(status["day_colour"].is_null());
    let left = good(
        &mut rpc,
        "horizon.get",
        json!({"id":quran_h,"include_left":true}),
    );
    assert_eq!(left["members"][0]["left_on"], "2031-05-13");
    // An attachment's dates stay editable, and it can be reopened or deleted.
    let reopened = good(
        &mut rpc,
        "project.membership_edit",
        json!({"op_id":"m2","horizon_id":quran_h,"project_id":quran,"left_on":null,
               "joined_on":"2031-05-02"}),
    );
    assert!(reopened["changed"]["memberships"][0]["left_on"].is_null());
    bad(
        &mut rpc,
        "project.membership_edit",
        json!({"op_id":"m3","horizon_id":quran_h,"project_id":quran,"left_on":"2031-05-01"}),
        "validation",
        Some("left_on"),
    );
    check(
        &mut rpc,
        "project_membership_remove",
        "project.membership_remove",
        json!({"op_id":"r1","horizon_id":quran_h,"project_id":quran}),
    );
    assert_eq!(
        good(
            &mut rpc,
            "horizon.get",
            json!({"id":quran_h,"include_left":true})
        )["members"],
        json!([])
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j5","horizon_id":quran_h,"project_id":quran,"kind":"growth",
               "joined_on":"2031-05-02"}),
    );
    let ended = check(
        &mut rpc,
        "horizon_end",
        "horizon.end",
        json!({"op_id":"x1","id":quran_h}),
    );
    assert_eq!(ended["changed"]["horizons"][0]["ended_on"], "2031-05-13");
    assert_eq!(ended["changed"]["memberships"][0]["left_on"], "2031-05-13");
    bad(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"x2","id":quran_h}),
        "validation",
        Some("id"),
    );
    assert_eq!(good(&mut rpc, "horizon.list", json!({})), json!([]));
    assert_eq!(
        good(&mut rpc, "horizon.list", json!({"include_ended":true}))[0]["id"],
        quran_h
    );
    let removed = check(
        &mut rpc,
        "horizon_remove",
        "horizon.remove",
        json!({"op_id":"d1","id":quran_h}),
    );
    assert_eq!(removed["changed"]["deleted"][0], quran_h);
    bad(
        &mut rpc,
        "horizon.get",
        json!({"id":quran_h}),
        "not_found",
        None,
    );
    // Sessions, projects and goals are untouched.
    assert_eq!(
        good(&mut rpc, "goals.list", json!({}))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        good(&mut rpc, "projects.list", json!({}))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // The single-horizon and excuse methods are gone.
    for method in ["horizon.set", "day.excuse", "day.unexcuse"] {
        let response = rpc.request(method, json!({"op_id":"gone"}));
        assert_eq!(response["error"]["code"], -32601, "{method}: {response}");
    }
}

#[test]
fn a_span_that_has_not_begun_is_removed_when_it_leaves() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let hz = added(
        &mut rpc,
        "horizon.add",
        "horizons",
        json!({"op_id":"h","name":"Health","start_day":"2031-06-01","block_days":7}),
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
        json!({"op_id":"j","horizon_id":hz,"project_id":p,"kind":"maintenance"}),
    )["changed"]["memberships"][0]["id"]
        .clone();
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["starts_in"], 18);
    assert!(status["horizons"][0]["day"].is_null());
    assert_eq!(status["next_checkpoint"]["date"], "2031-09-08");
    let left = good(&mut rpc, "project.leave", json!({"op_id":"l","id":span}));
    assert_eq!(left["changed"]["deleted"][0], span);
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","horizon_id":hz,"project_id":p,"kind":"maintenance"}),
    );
}

#[test]
fn red_breaks_the_streak_and_today_never_does() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-10T12:00:00+05:00");
    let long = add_horizon(&mut rpc, "h", "Quran 1000", "2031-05-10", Some(1000));
    let sprint = add_horizon(&mut rpc, "h2", "Challenge", "2031-05-10", Some(4));
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    // One project in two horizons counts once.
    for (op, hz) in [("j", &long), ("j2", &sprint)] {
        good(
            &mut rpc,
            "project.join",
            json!({"op_id":op,"horizon_id":hz,"project_id":quran,"kind":"growth"}),
        );
    }
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","project_id":quran,"period":"day","floor":15,"target":60,"ceiling":150}),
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
}
