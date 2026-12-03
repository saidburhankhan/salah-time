//! Checkpoint reviews per horizon (two horizons side by side, renew, end,
//! edits after reviews, review edit and delete) and the Month, Block and
//! Horizon reports (equal to `stats.table`).
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_clock::add_horizon,
    horizon_reports::table_minutes,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn checkpoint_dates(rpc: &mut Session, id: &str) -> Vec<(u64, String)> {
    good(rpc, "horizon.get", json!({"id":id}))["checkpoints"]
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

/// The goal of `horizon` among `goals.list` that counts `project`.
fn goal_of(rpc: &mut Session, horizon: &str, project: &str) -> String {
    good(rpc, "goals.list", json!({"include_ended":true}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["horizon_id"] == horizon && g["project_id"] == project)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn two_horizons_keep_separate_days_checkpoints_and_reviews() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2027-01-01T12:00:00+05:00");
    let quran_h = add_horizon(&mut rpc, "h1", "Quran 1000", "2027-01-01", Some(1000));
    let career_h = add_horizon(&mut rpc, "h2", "Career season", "2027-01-15", Some(40));
    let mut projects = Vec::new();
    for name in ["Quran", "Career", "Health"] {
        projects.push(added(
            &mut rpc,
            "project.add",
            "projects",
            json!({"op_id":format!("p{name}"),"name":name}),
        ));
    }
    let (quran, career, health) = (&projects[0], &projects[1], &projects[2]);
    // Each horizon has its own goals; the Health rule exists in both.
    for (op, hz, project, floor, target) in [
        ("g1", &quran_h, quran, 15, 60),
        ("g2", &quran_h, health, 10, 30),
        ("g3", &career_h, career, 30, 60),
        ("g4", &career_h, health, 5, 20),
    ] {
        good(
            &mut rpc,
            "goal.add",
            json!({"op_id":op,"horizon_id":hz,"kind":"growth","project_id":project,
                   "period":"day","floor":floor,"target":target}),
        );
    }
    let (career_goal, career_health) = (
        goal_of(&mut rpc, &career_h, career),
        goal_of(&mut rpc, &career_h, health),
    );
    // Separate Day N and checkpoints.
    let status = good(&mut rpc, "status.get", json!({}));
    let days: Vec<_> = status["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["name"].clone(),
                h["day"].clone(),
                h["starts_in"].clone(),
                h["goal_count"].clone(),
            )
        })
        .collect();
    assert_eq!(
        days,
        [
            (json!("Quran 1000"), json!(1), Value::Null, json!(2)),
            (json!("Career season"), Value::Null, json!(14), json!(2)),
        ]
    );
    assert_eq!(
        (
            &status["next_checkpoint"]["horizon_id"],
            &status["next_checkpoint"]["checkpoint"],
            &status["next_checkpoint"]["date"]
        ),
        (&json!(career_h), &json!(20), &json!("2027-02-03"))
    );
    let quran_dates = checkpoint_dates(&mut rpc, &quran_h);
    assert_eq!(quran_dates.len(), 10);
    assert_eq!(quran_dates[0], (100, "2027-04-10".into()));
    assert_eq!(quran_dates[9], (1000, "2029-09-26".into()));
    assert_eq!(
        checkpoint_dates(&mut rpc, &career_h),
        [(20, "2027-02-03".into()), (40, "2027-02-23".into())]
    );
    for (day, minutes) in [("2027-01-20", 40), ("2027-01-21", 5)] {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("s{day}"),"project_id":health,"date":day,"minutes":minutes}),
        );
    }
    drop(rpc);

    // 2027-02-24: Quran Day 55 with nothing due; Career Day 41 with both due.
    let mut rpc = Session::open(&h, "2027-02-24T12:00:00+05:00");
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["day"], 55);
    assert_eq!(status["horizons"][1]["day"], 41);
    assert_eq!(status["horizons"][0]["checkpoints_due"], 0);
    assert_eq!(status["horizons"][1]["checkpoints_due"], 2);
    // Each horizon colours its days with its own goals only.
    let week = good(&mut rpc, "report.week", json!({"week":"2027-01-20"}));
    let colours: Vec<_> = week["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| (h["id"].clone(), h["colours"]["red"].clone()))
        .collect();
    assert_eq!(
        colours,
        [(json!(quran_h), json!(7)), (json!(career_h), json!(7))]
    );
    let day = good(&mut rpc, "report.day", json!({"day":"2027-01-20"}));
    let per_horizon: Vec<_> = day["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            h["goals"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| (g["horizon_id"].clone(), g["progress"]["state"].clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        per_horizon,
        [
            vec![
                (json!(quran_h), json!("red")),
                (json!(quran_h), json!("green"))
            ],
            vec![
                (json!(career_h), json!("red")),
                (json!(career_h), json!("green"))
            ],
        ]
    );
    let mut fixtures = Fixtures::with_ids(&[&quran_h, &career_h, quran, career, health]);
    let pending = fixtures.check(
        "checkpoint_pending",
        rpc.request("checkpoint.pending", json!({})),
    );
    let listed: Vec<_> = pending["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["horizon"]["id"].clone(),
                p["checkpoint"].clone(),
                p["passed"].clone(),
            )
        })
        .collect();
    assert_eq!(listed, [(json!(career_h), json!(40), json!([20]))]);
    assert_eq!(pending["horizons"][0]["final"], true);
    assert_eq!(
        pending["horizons"][0]["horizon_decisions"],
        json!(["renew", "end"])
    );
    let pending_goals: Vec<_> = pending["horizons"][0]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(pending_goals, [career_goal.clone(), career_health.clone()]);
    assert_eq!(
        good(
            &mut rpc,
            "checkpoint.pending",
            json!({"horizon_id":quran_h})
        )["available"],
        false
    );
    // The intermediate checkpoint takes no horizon decision; Quran has none due.
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r0","horizon_id":career_h,"checkpoint":20,"horizon_decision":"end"}),
        "validation",
        Some("horizon_decision"),
    );
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r0b","horizon_id":quran_h,"checkpoint":100}),
        "validation",
        Some("checkpoint"),
    );
    // A decision names a goal of that horizon; tiers go with adjust only.
    let quran_goal = goal_of(&mut rpc, &quran_h, quran);
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r0c","horizon_id":career_h,"checkpoint":20,
               "decisions":[{"goal_id":quran_goal,"decision":"keep"}]}),
        "not_found",
        None,
    );
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r0d","horizon_id":career_h,"checkpoint":20,
               "decisions":[{"goal_id":career_goal,"decision":"keep","target":90}]}),
        "validation",
        Some("decisions"),
    );
    let first = fixtures.check(
        "checkpoint_review",
        rpc.request(
            "checkpoint.review",
            json!({"op_id":"r20","horizon_id":career_h,"checkpoint":20,
                   "note":"Steady","focus_project_id":career,
                   "decisions":[{"goal_id":career_goal,"decision":"keep"}]}),
        ),
    );
    let first_id = first["changed"]["checkpoint_reviews"][0]["id"].clone();
    // The final checkpoint needs the horizon decision.
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r40a","horizon_id":career_h,"checkpoint":40}),
        "validation",
        Some("horizon_decision"),
    );
    // Renew with Career adjusted (new tiers) and Health ended: the successor
    // starts with a copy of the Career goal only, at its new tiers.
    let renewed = fixtures.check(
        "checkpoint_review_renew",
        rpc.request(
            "checkpoint.review",
            json!({"op_id":"r40","horizon_id":career_h,"checkpoint":40,
                   "horizon_decision":"renew","renew_length_days":60,
                   "decisions":[
                       {"goal_id":career_health,"decision":"end"},
                       {"goal_id":career_goal,"decision":"adjust","floor":45,"target":90,
                        "note":"Harder"}]}),
        ),
    );
    let horizons = renewed["changed"]["horizons"].as_array().unwrap();
    assert_eq!(
        (&horizons[0]["id"], &horizons[0]["ended_on"]),
        (&json!(career_h), &json!("2027-02-23"))
    );
    let successor = horizons[1]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        (
            &horizons[1]["name"],
            &horizons[1]["start_day"],
            &horizons[1]["length_days"]
        ),
        (&json!("Career season"), &json!("2027-02-24"), &json!(60))
    );
    let decided = &renewed["changed"]["checkpoint_reviews"][0]["decisions"];
    assert_eq!(decided[0]["goal_id"], career_goal.as_str());
    assert_eq!(decided[0]["target"], 90.0);
    let next = good(&mut rpc, "horizon.get", json!({"id":successor}));
    // The successor starts with the same project list, in the same order,
    // even for a project whose goal was ended rather than copied.
    let names = |h: &Value| -> Vec<String> {
        h["horizon"]["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let old = good(&mut rpc, "horizon.get", json!({"id":career_h}));
    assert_eq!(names(&next), names(&old));
    assert_eq!(names(&next), ["Career", "Health"]);
    let copies: Vec<_> = next["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["project_id"].clone(),
                g["kind"].clone(),
                g["floor"].clone(),
                g["target"].clone(),
                g["starts_on"].clone(),
                g["horizon_name"].clone(),
            )
        })
        .collect();
    assert_eq!(
        copies,
        [(
            json!(career),
            json!("growth"),
            json!(45.0),
            json!(90.0),
            json!("2027-02-24"),
            json!("Career season")
        )],
        "Health ended; Career is carried with its new tiers"
    );
    assert_eq!(next["horizon"]["day"], 1);
    // The old horizon's goals ended with it.
    let old = good(
        &mut rpc,
        "horizon.get",
        json!({"id":career_h,"include_ended":true}),
    );
    assert!(
        old["goals"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["ends_on"] == "2027-02-23")
    );
    // Reviews stay per horizon.
    assert_eq!(
        good(
            &mut rpc,
            "checkpoint.reviews",
            json!({"horizon_id":quran_h})
        ),
        json!([])
    );
    let reviews = fixtures.check(
        "checkpoint_reviews",
        rpc.request("checkpoint.reviews", json!({"horizon_id":career_h})),
    );
    assert_eq!(reviews.as_array().unwrap().len(), 2);
    assert_eq!(reviews[0]["horizon_decision"], "renew");
    // A review's record is edited and deleted; the successor stays.
    let edited = fixtures.check(
        "checkpoint_edit",
        rpc.request(
            "checkpoint.edit",
            json!({"op_id":"e1","id":first_id,"note":"Kept going","focus_project_id":null,
                   "decisions":[{"goal_id":career_goal,"decision":"adjust","note":"More reading"}],
                   "expected_version":1}),
        ),
    );
    assert_eq!(
        edited["changed"]["checkpoint_reviews"][0]["decisions"][0]["decision"],
        "adjust"
    );
    bad(
        &mut rpc,
        "checkpoint.edit",
        json!({"op_id":"e2","id":first_id,"note":"x","expected_version":1}),
        "conflict",
        None,
    );
    let last_id = reviews[0]["id"].clone();
    fixtures.check(
        "checkpoint_remove",
        rpc.request("checkpoint.remove", json!({"op_id":"d1","id":last_id})),
    );
    assert!(good(&mut rpc, "horizon.get", json!({"id":successor}))["horizon"].is_object());
    assert_eq!(
        good(
            &mut rpc,
            "checkpoint.reviews",
            json!({"horizon_id":career_h})
        )
        .as_array()
        .unwrap()
        .len(),
        1
    );
    // The ended horizon has nothing due, even without its final review.
    assert_eq!(
        good(&mut rpc, "status.get", json!({}))["checkpoints_due"],
        0
    );
}

/// Every read of what is due for one horizon: `horizon.get.due`,
/// `checkpoint.pending` (the checkpoint it shows and those it passes) and
/// `status.horizons[].checkpoints_due`.
fn due_everywhere(rpc: &mut Session, id: &str) -> (Vec<Value>, Vec<Value>, Value) {
    let get: Vec<Value> = good(rpc, "horizon.get", json!({"id":id}))["due"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["checkpoint"].clone())
        .collect();
    let pending = good(rpc, "checkpoint.pending", json!({"horizon_id":id}));
    let mut listed = Vec::new();
    for p in pending["horizons"].as_array().unwrap() {
        listed.extend(p["passed"].as_array().unwrap().iter().cloned());
        listed.push(p["checkpoint"].clone());
    }
    let status = good(rpc, "status.get", json!({}));
    let count = status["horizons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["id"] == id)
        .map_or(json!(0), |h| h["checkpoints_due"].clone());
    (get, listed, count)
}

#[test]
fn edits_after_a_review_keep_due_reads_consistent_and_end_closes_the_horizon() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-01-01T12:00:00+05:00");
    let hz = add_horizon(&mut rpc, "h", "Quran 1000", "2031-01-01", Some(1000));
    let mut goals = Vec::new();
    for name in ["Quran", "Health"] {
        let project = added(
            &mut rpc,
            "project.add",
            "projects",
            json!({"op_id":format!("p{name}"),"name":name}),
        );
        goals.push(added(
            &mut rpc,
            "goal.add",
            "goals",
            json!({"op_id":format!("g{name}"),"horizon_id":hz,"project_id":project,
                   "period":"day","target":30}),
        ));
    }
    // Day 100 (2031-04-10): checkpoint 100 is reviewed.
    let mut rpc = Session::open(&h, "2031-04-10T12:00:00+05:00");
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r100","horizon_id":hz,"checkpoint":100,
               "decisions":[{"goal_id":goals[0],"decision":"keep"}]}),
    );
    assert_eq!(due_everywhere(&mut rpc, &hz), (vec![], vec![], json!(0)));
    // Day 152 (2031-06-01): edits are always allowed. Every 30 days: 120 and
    // 150 come after the reviewed 100, so 150 shows and passes 120.
    let mut rpc = Session::open(&h, "2031-06-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"e30","id":hz,"checkpoint_every":30}),
    );
    assert_eq!(
        due_everywhere(&mut rpc, &hz),
        (
            vec![json!(120), json!(150)],
            vec![json!(120), json!(150)],
            json!(2)
        )
    );
    // Shortened below the reviewed checkpoint: only the final day 50 is due,
    // and the review of 100 stays as history off the schedule.
    good(
        &mut rpc,
        "horizon.edit",
        json!({"op_id":"e50","id":hz,"length_days":50,"checkpoint_every":100}),
    );
    assert_eq!(
        due_everywhere(&mut rpc, &hz),
        (vec![json!(50)], vec![json!(50)], json!(1))
    );
    let checkpoints = good(&mut rpc, "horizon.get", json!({"id":hz}))["checkpoints"].clone();
    let listed: Vec<_> = checkpoints
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["checkpoint"].clone(),
                c["scheduled"].clone(),
                c["review_id"].is_string(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (json!(25), json!(true), false),
            (json!(50), json!(true), false),
            (json!(100), json!(false), true)
        ]
    );
    // Ended at the final checkpoint, however late: the horizon and its
    // goals end on Day 50.
    let ended = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r50","horizon_id":hz,"checkpoint":50,"horizon_decision":"end",
               "decisions":[{"goal_id":goals[0],"decision":"end"}]}),
    );
    assert_eq!(ended["changed"]["horizons"][0]["ended_on"], "2031-02-19");
    let left: Vec<_> = ended["changed"]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["ends_on"].clone())
        .collect();
    assert_eq!(left, [json!("2031-02-19"), json!("2031-02-19")]);
    assert_eq!(ended["changed"]["horizons"].as_array().unwrap().len(), 1);
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"], json!([]));
    assert_eq!(status["checkpoints_due"], 0);
    // An intermediate replace ends the goal like `goal.end` (its last full
    // period); the new goal is added separately.
    let other = add_horizon(&mut rpc, "h2", "Short", "2031-05-01", Some(20));
    let project = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"p3","name":"Walk"}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, "2031-05-20T12:00:00+05:00");
    let walk = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g3","horizon_id":other,"kind":"process","project_id":project,
               "period":"day","target":20}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, "2031-06-01T12:00:00+05:00");
    let closed = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r10","horizon_id":other,"checkpoint":10,
               "decisions":[{"goal_id":walk,"decision":"replace"}]}),
    );
    assert_eq!(closed["changed"]["goals"][0]["ends_on"], "2031-05-31");
}

#[test]
fn month_block_and_horizon_reports_match_fixtures_and_stats_table() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-03-01T12:00:00+05:00");
    let hz = added(
        &mut rpc,
        "horizon.add",
        "horizons",
        json!({"op_id":"h","name":"Quran 100","start_day":"2031-03-01","block_days":30,
               "length_days":100,"checkpoint_every":30,"outcome":"Read a juz unaided"}),
    );
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran","color":"#4c8bf5"}),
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
    for (op, params) in [
        (
            "g1",
            json!({"kind":"growth","project_id":quran,"period":"day","floor":15,"target":60}),
        ),
        (
            "g2",
            json!({"kind":"limit","project_id":killing,"period":"day","direction":"at_most",
                   "target":30,"ceiling":60}),
        ),
        (
            "g3",
            json!({"kind":"growth","project_id":quran,"period":"month","floor":600,
                   "target":1200}),
        ),
        ("g4", json!({"period":"month","target":3000})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        params["horizon_id"] = json!(hz);
        good(&mut rpc, "goal.add", params);
    }
    let score = added(
        &mut rpc,
        "metric.add",
        "metrics",
        json!({"op_id":"m","name":"Score","kind":"count"}),
    );
    let test = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"t","title":"Block test","project_id":quran,"outcome_test":true,
               "date":"2031-05-02","block":"fajr"}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    for (op, params) in [
        (
            "s1",
            json!({"item_id":test,"date":"2031-05-02","minutes":30,"values":{score.clone(): 8}}),
        ),
        (
            "s2",
            json!({"project_id":quran,"date":"2031-04-20","minutes":90}),
        ),
        (
            "s3",
            json!({"project_id":quran,"date":"2031-05-12","minutes":60,"values":{"distractions":1}}),
        ),
        (
            "s4",
            json!({"project_id":work,"date":"2031-05-12","minutes":240}),
        ),
        (
            "s5",
            json!({"project_id":killing,"date":"2031-05-13","minutes":45}),
        ),
        ("s6", json!({"project_id":quran,"minutes":20})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "session.log", params);
    }
    let mut fixtures = Fixtures::with_ids(&[&hz, &quran, &work, &killing, &score, &test]);

    let month = fixtures.check(
        "report_month",
        rpc.request("report.month", json!({"month":"2031-05"})),
    );
    assert_eq!(
        (&month["month"], &month["from"], &month["to"]),
        (
            &json!("2031-05"),
            &json!("2031-05-01"),
            &json!("2031-05-31")
        )
    );
    assert_eq!(month["available"], true);
    let horizons = month["horizons"].as_array().unwrap();
    assert_eq!(horizons.len(), 1);
    let goals = horizons[0]["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 2, "its month goals");
    assert_eq!(
        goals[0]["progress"]["value"],
        json!(table_minutes(&mut rpc, "2031-05-01", "2031-05-31", &quran).as_f64())
    );
    assert_eq!(goals[0]["progress"]["value"], 110.0);
    assert_eq!(goals[0]["progress"]["state"], "red");
    assert_eq!(goals[0]["kind"], "growth");
    assert_eq!(horizons[0]["colours"]["green"], 1, "05-12 reached 60");
    let stats = good(
        &mut rpc,
        "stats.get",
        json!({"from":"2031-05-01","to":"2031-05-31"}),
    );
    assert_eq!(
        month["all_work"]["minutes"],
        stats["totals"]["all_work_minutes"]
    );
    assert_eq!(month["all_work"]["minutes"], 350, "KillingTime is excluded");
    assert_eq!(month["all_work"]["previous_minutes"], 90);
    assert_eq!(goals[1]["progress"]["value"], 350.0);

    // Block 3 of 30 days: 2031-04-30 .. 2031-05-29.
    let block = fixtures.check(
        "report_block",
        rpc.request("report.block", json!({"horizon_id":hz})),
    );
    assert_eq!(
        (
            &block["block"],
            &block["from"],
            &block["to"],
            &block["available"]
        ),
        (
            &json!(3),
            &json!("2031-04-30"),
            &json!("2031-05-29"),
            &json!(true)
        )
    );
    let goals = block["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 4);
    assert_eq!(block["tests"][0]["title"], "Block test");
    assert_eq!(block["tests"][0]["values"][0]["value"], 8.0);
    // 15 days so far: 05-02 yellow, 05-12 green, today 05-14 yellow, the rest red.
    let c = &goals[0]["counts"];
    assert_eq!(
        (&c["green"], &c["yellow"], &c["red"]),
        (&json!(1), &json!(2), &json!(12))
    );
    let k = &goals[1]["counts"];
    assert_eq!((&k["yellow"], &k["green"]), (&json!(1), &json!(14)));
    // The horizon's own day colours: the worst of both goals each day.
    let a = &block["adherence"];
    assert_eq!(
        (&a["green"], &a["yellow"], &a["red"], &a["scored"]),
        (&json!(1), &json!(2), &json!(12), &json!(15))
    );
    let first = good(&mut rpc, "report.block", json!({"horizon_id":hz,"block":1}));
    assert_eq!(
        (&first["from"], &first["to"]),
        (&json!("2031-03-01"), &json!("2031-03-30"))
    );
    bad(
        &mut rpc,
        "report.block",
        json!({"horizon_id":hz,"block":0}),
        "validation",
        Some("block"),
    );
    bad(
        &mut rpc,
        "report.block",
        json!({}),
        "validation",
        Some("params"),
    );
    bad(
        &mut rpc,
        "report.month",
        json!({"month":"2031-5"}),
        "validation",
        Some("month"),
    );

    let horizon = fixtures.check(
        "report_horizon",
        rpc.request("report.horizon", json!({"horizon_id":hz})),
    );
    assert_eq!(horizon["available"], true);
    assert_eq!(
        (
            &horizon["horizon"]["day"],
            &horizon["horizon"]["length_days"]
        ),
        (&json!(75), &json!(100))
    );
    let q = &horizon["goals"][0];
    let blocks: Vec<_> = q["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["block"].as_i64().unwrap())
        .collect();
    assert_eq!(blocks, [1, 2, 3]);
    let checkpoints: Vec<_> = horizon["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["checkpoint"].as_i64().unwrap())
        .collect();
    assert_eq!(checkpoints, [30, 60, 90, 100]);
    assert_eq!(horizon["tests"].as_array().unwrap().len(), 1);
    assert_eq!(horizon["goals"].as_array().unwrap().len(), 4);
    assert_eq!(horizon["adherence"].as_array().unwrap().len(), 3);

    // A horizon in its first month offers neither report yet; Horizon from Day 1.
    let early = Harness::new();
    let mut fresh = Session::open(&early, NOW);
    let fresh_h = add_horizon(&mut fresh, "h", "Fresh", "2031-05-01", None);
    assert_eq!(
        good(&mut fresh, "report.month", json!({}))["available"],
        false
    );
    assert_eq!(
        good(&mut fresh, "report.block", json!({"horizon_id":fresh_h}))["available"],
        false
    );
    assert_eq!(
        good(&mut fresh, "report.horizon", json!({"horizon_id":fresh_h}))["available"],
        true
    );
}

#[test]
fn a_horizon_shorter_than_its_block_has_one_block_of_its_length() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2027-01-01T12:00:00+05:00");
    let short = add_horizon(&mut rpc, "h1", "Career season", "2027-01-01", Some(40));
    let long = add_horizon(&mut rpc, "h2", "Quran 1000", "2027-01-01", Some(1000));
    let open = add_horizon(&mut rpc, "h3", "Open", "2027-01-01", None);
    drop(rpc);
    // Day 40 (2027-02-09): still block 1; the Block report is not yet available.
    let mut rpc = Session::open(&h, "2027-02-09T12:00:00+05:00");
    let block = |rpc: &mut Session, id: &str| good(rpc, "report.block", json!({"horizon_id":id}));
    let r = block(&mut rpc, &short);
    assert_eq!(
        (&r["block"], &r["from"], &r["to"], &r["available"]),
        (
            &json!(1),
            &json!("2027-01-01"),
            &json!("2027-02-09"),
            &json!(false)
        )
    );
    assert_eq!(r["horizon"]["block_days"], 100);
    assert_eq!(r["horizon"]["effective_block_days"], 40);
    assert_eq!(r["horizon"]["block"], 1);
    let horizon = good(&mut rpc, "report.horizon", json!({"horizon_id":short}));
    let blocks = horizon["adherence"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(
        (&blocks[0]["from"], &blocks[0]["to"]),
        (&json!("2027-01-01"), &json!("2027-02-09"))
    );
    drop(rpc);
    // Day 41: the Block report of the 40-day horizon is available; the others unchanged.
    let mut rpc = Session::open(&h, "2027-02-10T12:00:00+05:00");
    let r = good(
        &mut rpc,
        "report.block",
        json!({"horizon_id":short,"block":1}),
    );
    assert_eq!(
        (&r["to"], &r["available"]),
        (&json!("2027-02-09"), &json!(true))
    );
    for id in [&long, &open] {
        let r = block(&mut rpc, id);
        assert_eq!(
            (&r["block"], &r["from"], &r["to"], &r["available"]),
            (
                &json!(1),
                &json!("2027-01-01"),
                &json!("2027-04-10"),
                &json!(false)
            )
        );
        assert_eq!(r["horizon"]["effective_block_days"], 100);
    }
}
