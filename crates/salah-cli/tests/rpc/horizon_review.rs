//! Horizon stage 1.4: Month, Block and Horizon reports (equal to
//! `stats.table`) and the checkpoint review.
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_reports::table_minutes,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn due(rpc: &mut Session) -> Vec<(Value, Value)> {
    good(rpc, "horizon.get", json!({}))["due"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["project"]["name"].clone(), d["checkpoint"].clone()))
        .collect()
}

#[test]
fn goals_due_on_the_same_day_share_one_review_and_renew_restarts_the_goal() {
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
        json!({"op_id":"q","name":"Quran","color":"#4c8bf5"}),
    );
    let health = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"he","name":"Health","color":"#2e7d32"}),
    );
    // Quran: 20 days, checkpoints 10 and 20. Health: 10 days, 5 and 10.
    // Both reach a checkpoint on goal day 10 (2031-05-10).
    let q = added(
        &mut rpc,
        "project.join",
        "memberships",
        json!({"op_id":"j1","project_id":quran,"kind":"growth","length_days":20,
               "checkpoint_every":10,"outcome":"Read a juz unaided"}),
    );
    let he = added(
        &mut rpc,
        "project.join",
        "memberships",
        json!({"op_id":"j2","project_id":health,"kind":"maintenance","length_days":10,
               "checkpoint_every":7}),
    );
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","project_id":quran,"period":"day","floor":15,"target":60}),
    );
    let score = added(
        &mut rpc,
        "metric.add",
        "metrics",
        json!({"op_id":"m","name":"Score","kind":"count"}),
    );
    for (op, title, day, value) in [
        ("t1", "Day 3 test", "2031-05-03", 4),
        ("t2", "Day 9 test", "2031-05-09", 7),
    ] {
        let test = added(
            &mut rpc,
            "item.add",
            "items",
            json!({"op_id":op,"title":title,"project_id":quran,"outcome_test":true,
                   "date":day,"block":"fajr"}),
        );
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("s{op}"),"item_id":test,"date":day,"minutes":20,
                   "values":{score.clone(): value}}),
        );
    }
    for (day, minutes) in [("2031-05-06", 60), ("2031-05-08", 30)] {
        good(
            &mut rpc,
            "session.log",
            json!({"op_id":format!("l{day}"),"project_id":quran,"date":day,"minutes":minutes}),
        );
    }
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    assert_eq!(
        due(&mut rpc),
        [
            (json!("Health"), json!(7)),
            (json!("Quran"), json!(10)),
            (json!("Health"), json!(10))
        ]
    );
    // status.get counts every due checkpoint for the bar and the app.
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizon"]["checkpoints_due"], 3);
    let mut fixtures = Fixtures::with_ids(&[&quran, &health, &q, &he, &score]);
    let pending = fixtures.check(
        "checkpoint_pending",
        rpc.request("checkpoint.pending", json!({})),
    );
    assert_eq!(pending["available"], true);
    let goals = pending["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 2, "one review for both goals");
    assert!(goals.iter().all(|g| g["date"] == "2031-05-10"));
    let (gq, gh) = (&goals[0], &goals[1]);
    assert_eq!(gq["membership_id"], q);
    assert_eq!(
        (&gq["checkpoint"], &gq["final"], &gq["since"]),
        (&json!(10), &json!(false), &json!("2031-05-01"))
    );
    assert_eq!(gq["decisions"], json!(["keep", "adjust", "end", "replace"]));
    assert_eq!(gq["minutes"], 130);
    assert_eq!(
        gq["minutes"],
        table_minutes(&mut rpc, "2031-05-01", "2031-05-10", &quran)
    );
    assert_eq!(gq["tests"].as_array().unwrap().len(), 2);
    assert_eq!(gq["tests"][1]["values"][0]["value"], 7.0);
    // 05-06 green, 05-08 and the test days yellow, the rest red.
    assert_eq!(
        (
            &gq["adherence"]["green"],
            &gq["adherence"]["yellow"],
            &gq["adherence"]["red"]
        ),
        (&json!(1), &json!(3), &json!(6))
    );
    assert_eq!(gq["adherence"]["green_percent"], 10.0);
    assert_eq!(
        (&gh["checkpoint"], &gh["final"], &gh["passed"]),
        (&json!(10), &json!(true), &json!([7]))
    );
    assert_eq!(gh["decisions"], json!(["renew", "end", "replace"]));
    assert_eq!(gh["previous"]["goal_day"], 7);
    assert_eq!(gh["since"], "2031-05-08");

    // Rejected: a checkpoint not due, a decision its checkpoint does not
    // allow, two decisions on one goal, renew fields without renew, nothing.
    let decide = |m: &str, c: u32, d: &str| json!({"membership_id":m,"checkpoint":c,"decision":d});
    for (op, decisions, field) in [
        ("x1", json!([decide(&q, 20, "keep")]), "checkpoint"),
        ("x2", json!([decide(&he, 10, "keep")]), "decision"),
        ("x3", json!([decide(&q, 10, "renew")]), "decision"),
        (
            "x4",
            json!([decide(&q, 10, "keep"), decide(&q, 10, "end")]),
            "decisions",
        ),
        (
            "x5",
            json!([{"membership_id":q,"checkpoint":10,"decision":"keep","renew_length_days":5}]),
            "renew_length_days",
        ),
        ("x6", json!([]), "decisions"),
    ] {
        bad(
            &mut rpc,
            "checkpoint.review",
            json!({"op_id":op,"decisions":decisions}),
            "validation",
            Some(field),
        );
    }
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"x7","decisions":[decide("missing", 10, "keep")]}),
        "not_found",
        None,
    );

    let params = json!({"op_id":"review-1","note":"Both on track","focus_project_id":quran,
    "decisions":[
        {"membership_id":q,"checkpoint":10,"decision":"keep","note":"Steady"},
        {"membership_id":he,"checkpoint":10,"decision":"renew","renew_length_days":30}
    ]});
    let saved = fixtures.check(
        "checkpoint_review",
        rpc.request("checkpoint.review", params.clone()),
    );
    let review = &saved["changed"]["checkpoint_reviews"][0];
    assert_eq!(review["day"], "2031-05-14");
    assert_eq!(review["decisions"].as_array().unwrap().len(), 2);
    assert_eq!(review["focus_project"]["name"], "Quran");
    let spans = saved["changed"]["memberships"].as_array().unwrap();
    assert_eq!(spans.len(), 2, "the closed span and the renewed one");
    assert_eq!(
        (&spans[0]["id"], &spans[0]["left_on"]),
        (&json!(he), &json!("2031-05-10")),
        "a final checkpoint keeps the goal's last day, however late the review"
    );
    assert_eq!(
        (
            &spans[1]["joined_on"],
            &spans[1]["length_days"],
            &spans[1]["kind"],
            &spans[1]["checkpoint_every"]
        ),
        (
            &json!("2031-05-11"),
            &json!(30),
            &json!("maintenance"),
            &json!(7)
        )
    );
    // Replaying the op returns the same result.
    let again = good(&mut rpc, "checkpoint.review", params);
    assert_eq!(again["changed"], saved["changed"]);

    // Renewed the day after goal day 10: goal day 4 of 30 on 05-14,
    // checkpoints from the new span.
    let horizon = good(&mut rpc, "horizon.get", json!({}));
    let renewed = horizon["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["project_id"] == health)
        .unwrap();
    assert_eq!(
        (
            &renewed["goal_day"],
            &renewed["length_days"],
            &renewed["next_checkpoint"]["goal_day"]
        ),
        (&json!(4), &json!(30), &json!(7))
    );
    assert!(due(&mut rpc).is_empty(), "checkpoint 7 passed with 10");
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizon"]["checkpoints_due"], 0);
    let pending = good(&mut rpc, "checkpoint.pending", json!({}));
    assert_eq!(pending["available"], false);
    assert_eq!(pending["focus"]["name"], "Quran");
    // A decided checkpoint is no longer due.
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"x8","decisions":[decide(&q, 10, "adjust")]}),
        "validation",
        Some("checkpoint"),
    );
    fixtures.check(
        "checkpoint_reviews",
        rpc.request("checkpoint.reviews", json!({})),
    );
    let report = good(&mut rpc, "report.horizon", json!({}));
    let quran_goal = &report["goals"][0];
    assert_eq!(quran_goal["checkpoints"][0]["decision"], "keep");
    let closed = report["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["membership_id"] == he)
        .unwrap();
    assert_eq!(closed["left_on"], "2031-05-10");
    assert_eq!(closed["checkpoints"][1]["decision"], "renew");
}

#[test]
fn month_block_and_horizon_reports_match_fixtures_and_stats_table() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-03-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-03-01","block_days":30}),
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
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j1","project_id":quran,"kind":"growth","length_days":100,
               "checkpoint_every":30,"outcome":"Read a juz unaided"}),
    );
    good(
        &mut rpc,
        "project.join",
        json!({"op_id":"j2","project_id":killing,"kind":"limit"}),
    );
    for (op, params) in [
        (
            "g1",
            json!({"project_id":quran,"period":"day","floor":15,"target":60}),
        ),
        (
            "g2",
            json!({"project_id":killing,"period":"day","direction":"at_most","target":30,"ceiling":60}),
        ),
        (
            "g3",
            json!({"project_id":quran,"period":"month","floor":600,"target":1200}),
        ),
        ("g4", json!({"period":"month","target":3000})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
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
    let mut fixtures = Fixtures::with_ids(&[&quran, &work, &killing, &score, &test]);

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
    let names: Vec<_> = month["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["project"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Quran", "KillingTime"], "Work is not a member");
    for p in month["projects"].as_array().unwrap() {
        let id = p["project"]["id"].as_str().unwrap();
        assert_eq!(
            p["minutes"],
            table_minutes(&mut rpc, "2031-05-01", "2031-05-31", id)
        );
        assert_eq!(
            p["previous_minutes"],
            table_minutes(&mut rpc, "2031-04-01", "2031-04-30", id)
        );
    }
    let q = &month["projects"][0];
    assert_eq!(
        (&q["minutes"], &q["previous_minutes"]),
        (&json!(110), &json!(90))
    );
    assert_eq!(q["change_minutes"], 20);
    assert_eq!(q["goals"][0]["progress"]["value"], 110.0);
    assert_eq!(q["goals"][0]["progress"]["state"], "red");
    assert_eq!(q["colours"]["green"], 1, "05-12 reached 60");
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
    assert_eq!(month["all_work"]["goals"][0]["progress"]["value"], 350.0);

    // Block 3 of 30 days: 2031-04-30 .. 2031-05-29.
    let block = fixtures.check("report_block", rpc.request("report.block", json!({})));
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
    for p in block["projects"].as_array().unwrap() {
        let id = p["project"]["id"].as_str().unwrap();
        assert_eq!(
            p["minutes"],
            table_minutes(&mut rpc, "2031-04-30", "2031-05-29", id)
        );
    }
    let q = &block["projects"][0];
    assert_eq!(q["hours"], 1.8);
    assert_eq!(q["tests"][0]["title"], "Block test");
    assert_eq!(q["tests"][0]["values"][0]["value"], 8.0);
    // 15 days so far: 05-02 yellow, 05-12 green, today 05-14 yellow, the rest red.
    let a = &q["adherence"];
    assert_eq!(
        (&a["green"], &a["yellow"], &a["red"], &a["scored"]),
        (&json!(1), &json!(2), &json!(12), &json!(15))
    );
    assert_eq!(a["red_percent"], 80.0);
    let k = &block["projects"][1]["adherence"];
    assert_eq!((&k["yellow"], &k["green"]), (&json!(1), &json!(14)));
    // An excused day leaves the denominator and is counted apart.
    good(
        &mut rpc,
        "day.excuse",
        json!({"op_id":"x","day":"2031-05-03","reason":"sick"}),
    );
    let excused = good(&mut rpc, "report.block", json!({"block":3}));
    let a = &excused["projects"][0]["adherence"];
    assert_eq!((&a["excused"], &a["scored"]), (&json!(1), &json!(14)));
    good(
        &mut rpc,
        "day.unexcuse",
        json!({"op_id":"ux","day":"2031-05-03"}),
    );
    let first = good(&mut rpc, "report.block", json!({"block":1}));
    assert_eq!(
        (&first["from"], &first["to"]),
        (&json!("2031-03-01"), &json!("2031-03-30"))
    );
    bad(
        &mut rpc,
        "report.block",
        json!({"block":0}),
        "validation",
        Some("block"),
    );
    bad(
        &mut rpc,
        "report.month",
        json!({"month":"2031-5"}),
        "validation",
        Some("month"),
    );

    let horizon = fixtures.check("report_horizon", rpc.request("report.horizon", json!({})));
    assert_eq!(horizon["available"], true);
    assert_eq!(horizon["horizon"]["day"], 75);
    let q = &horizon["goals"][0];
    assert_eq!(
        (&q["goal_day"], &q["length_days"]),
        (&json!(75), &json!(100))
    );
    let blocks: Vec<_> = q["adherence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["block"].as_i64().unwrap())
        .collect();
    assert_eq!(blocks, [1, 2, 3]);
    let checkpoints: Vec<_> = q["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["goal_day"].as_i64().unwrap())
        .collect();
    assert_eq!(checkpoints, [30, 60, 90, 100]);
    assert_eq!(q["tests"].as_array().unwrap().len(), 1);
    assert!(horizon["goals"][1]["length_days"].is_null(), "open-ended");

    // A horizon in its first month offers neither report yet; Horizon from Day 1.
    let early = Harness::new();
    let mut fresh = Session::open(&early, NOW);
    good(
        &mut fresh,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-01"}),
    );
    assert_eq!(
        good(&mut fresh, "report.month", json!({}))["available"],
        false
    );
    assert_eq!(
        good(&mut fresh, "report.block", json!({}))["available"],
        false
    );
    assert_eq!(
        good(&mut fresh, "report.horizon", json!({}))["available"],
        true
    );
}

/// Every read of what is due: `horizon.get.due`, `checkpoint.pending` (the
/// checkpoint it shows and those it passes) and `status.horizon.checkpoints_due`.
fn due_everywhere(rpc: &mut Session) -> (Vec<Value>, Vec<Value>, Value) {
    let get: Vec<Value> = good(rpc, "horizon.get", json!({}))["due"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["checkpoint"].clone())
        .collect();
    let pending = good(rpc, "checkpoint.pending", json!({}));
    let mut listed = Vec::new();
    for g in pending["goals"].as_array().unwrap() {
        listed.extend(g["passed"].as_array().unwrap().iter().cloned());
        listed.push(g["checkpoint"].clone());
    }
    let status = good(rpc, "status.get", json!({}));
    (get, listed, status["horizon"]["checkpoints_due"].clone())
}

#[test]
fn membership_edits_after_a_decision_keep_every_due_read_consistent() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-01-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-01-01"}),
    );
    let mut spans = Vec::new();
    for name in ["Quran", "Health"] {
        let project = added(
            &mut rpc,
            "project.add",
            "projects",
            json!({"op_id":format!("p{name}"),"name":name}),
        );
        spans.push(added(
            &mut rpc,
            "project.join",
            "memberships",
            json!({"op_id":format!("j{name}"),"project_id":project,"kind":"growth",
                   "length_days":1000,"checkpoint_every":100}),
        ));
    }
    let (q, he) = (&spans[0], &spans[1]);
    // Goal day 100 (2031-04-10): checkpoint 100 of both is kept.
    let mut rpc = Session::open(&h, "2031-04-10T12:00:00+05:00");
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r100","decisions":[
            {"membership_id":q,"checkpoint":100,"decision":"keep"},
            {"membership_id":he,"checkpoint":100,"decision":"keep"}
        ]}),
    );
    // The goal cannot end on or before a decided checkpoint.
    for length in [50, 100] {
        bad(
            &mut rpc,
            "project.membership_edit",
            json!({"op_id":format!("e{length}"),"id":q,"length_days":length}),
            "validation",
            Some("length_days"),
        );
    }
    // Goal day 152 (2031-06-01): Quran shortened to 120 days has its final
    // checkpoint due; Health checked every 30 days passes 120 for 150.
    let mut rpc = Session::open(&h, "2031-06-01T12:00:00+05:00");
    good(
        &mut rpc,
        "project.membership_edit",
        json!({"op_id":"e120","id":q,"length_days":120}),
    );
    good(
        &mut rpc,
        "project.membership_edit",
        json!({"op_id":"e30","id":he,"checkpoint_every":30}),
    );
    let (get, pending, count) = due_everywhere(&mut rpc);
    assert_eq!(get, [json!(120), json!(120), json!(150)]);
    let mut sorted = pending.clone();
    sorted.sort_by_key(|c| c.as_u64());
    assert_eq!(sorted, get);
    assert_eq!(count, 3);
    let page = good(&mut rpc, "checkpoint.pending", json!({}));
    let quran = page["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["membership_id"] == *q)
        .unwrap();
    assert_eq!(
        (&quran["checkpoint"], &quran["final"]),
        (&json!(120), &json!(true))
    );
    // The final checkpoint is decided, and closes on its own day (goal day 120).
    let saved = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r120","decisions":[{"membership_id":q,"checkpoint":120,"decision":"end"}]}),
    );
    assert_eq!(saved["changed"]["memberships"][0]["left_on"], "2031-04-30");
    assert_eq!(
        due_everywhere(&mut rpc),
        (
            vec![json!(120), json!(150)],
            vec![json!(120), json!(150)],
            json!(2)
        )
    );
}

#[test]
fn a_final_decision_closes_the_goal_on_its_last_day_however_late() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-05-01T12:00:00+05:00");
    good(
        &mut rpc,
        "horizon.set",
        json!({"op_id":"h","start_day":"2031-05-01"}),
    );
    let mut spans = Vec::new();
    for name in ["Quran", "Health"] {
        let project = added(
            &mut rpc,
            "project.add",
            "projects",
            json!({"op_id":format!("p{name}"),"name":name}),
        );
        spans.push(added(
            &mut rpc,
            "project.join",
            "memberships",
            json!({"op_id":format!("j{name}"),"project_id":project,"kind":"growth",
                   "length_days":10,"checkpoint_every":7}),
        ));
    }
    let renew = |op: &str, m: &str| json!({"op_id":op,"decisions":[{"membership_id":m,"checkpoint":10,"decision":"renew"}]});
    // Held on goal day 10 (2031-05-10) and three days late (2031-05-13):
    // both close on goal day 10 and renew from the next day.
    for (now, m) in [
        ("2031-05-10T12:00:00+05:00", &spans[0]),
        ("2031-05-13T12:00:00+05:00", &spans[1]),
    ] {
        let mut rpc = Session::open(&h, now);
        let saved = good(&mut rpc, "checkpoint.review", renew(&format!("r{m}"), m));
        let spans = saved["changed"]["memberships"].as_array().unwrap();
        assert_eq!(
            (&spans[0]["left_on"], &spans[1]["joined_on"]),
            (&json!("2031-05-10"), &json!("2031-05-11"))
        );
    }
}
