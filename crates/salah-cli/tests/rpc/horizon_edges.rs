//! Edge cases of horizons over RPC: open-ended renewals, empty horizons,
//! archived projects, checkpoint decision errors, the renew/remove cascade,
//! `report.series` rejections and the streak across horizon boundaries.
use super::{
    Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

const EARLY: &str = "2031-05-01T12:00:00+05:00";

fn project(rpc: &mut Session, name: &str) -> String {
    added(
        rpc,
        "project.add",
        "projects",
        json!({"op_id":format!("p-{name}"),"name":name}),
    )
}

fn goal_of(rpc: &mut Session, id: &str, goal: &str) -> Value {
    good(rpc, "goals.list", json!({"include_ended":true}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == goal)
        .unwrap_or_else(|| panic!("goal {goal} of {id}"))
        .clone()
}

fn log(rpc: &mut Session, project: &str, date: &str, minutes: u32) {
    good(
        rpc,
        "session.log",
        json!({"op_id":format!("log-{project}-{date}"),"project_id":project,"date":date,
               "minutes":minutes}),
    );
}

fn project_names(rpc: &mut Session, horizon: &str) -> Vec<String> {
    good(rpc, "horizon.get", json!({"id":horizon}))["horizon"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

// ---------------------------------------------------------------- empty horizon

#[test]
fn a_horizon_without_goals_answers_every_read() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let open = add_horizon(&mut rpc, "o", "Empty", "2031-05-01", None);
    // Day 25 of 20: the halfway (10) and final (20) checkpoints are due.
    let short = add_horizon(&mut rpc, "s", "Short", "2031-04-20", Some(20));

    let got = good(&mut rpc, "horizon.get", json!({"id":open}));
    assert_eq!(got["goals"], json!([]));
    assert_eq!(got["horizon"]["goal_count"], 0);
    assert_eq!(got["horizon"]["projects"], json!([]));

    for range in ["day", "week", "month", "block", "all"] {
        let s = good(
            &mut rpc,
            "report.series",
            json!({"horizon_id":open,"range":range}),
        );
        assert_eq!(s["minutes"], 0, "{range}");
        assert_eq!(s["goals"], json!([]), "{range}");
        assert_eq!(s["goal_buckets"], json!([]), "{range}");
        assert!(
            s["periods"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["colour"].is_null() && p["floor"].is_null() && p["target"].is_null()),
            "{range}: {s}"
        );
        assert!(
            s["days"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["colour"].is_null() && d["over"] == false),
            "{range}"
        );
    }
    let custom = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":open,"range":"custom","from":"2031-05-01","to":"2031-05-14"}),
    );
    assert_eq!(custom["periods"].as_array().unwrap().len(), 14);

    let cards = good(&mut rpc, "report.horizons", json!({}));
    assert_eq!(cards.as_array().unwrap().len(), 2);
    let card = &cards[0];
    assert!(card["colour"].is_null());
    assert_eq!(card["over"], false);
    // No goal scores, so no day is red: a day with colour null counts.
    assert_eq!(card["streak"], 14);
    assert_eq!(card["week"]["red"], 0);
    assert_eq!(card["week"]["none"], 3);

    let day = good(&mut rpc, "report.day", json!({}));
    assert_eq!(day["available"], true);
    assert!(day["horizon"]["colour"].is_null());
    for horizon in day["horizons"].as_array().unwrap() {
        assert_eq!(horizon["goals"], json!([]));
        assert!(horizon["colour"].is_null());
        assert_eq!(horizon["minutes"], 0);
    }

    let all = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":open,"range":"all"}),
    );
    assert_eq!(all["goals"], json!([]));
    let days = all["days"].as_array().unwrap();
    assert!(!days.is_empty() && days.iter().all(|d| d["colour"].is_null()));

    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["goals"], json!([]));
    assert!(status["day_colour"].is_null());
    assert_eq!(status["checkpoints_due"], 2);
    assert!(
        status["horizons"]
            .as_array()
            .unwrap()
            .iter()
            .all(|h| h["goal_count"] == 0)
    );

    // Both checkpoints of Short are due with no goals to decide on.
    let pending = good(&mut rpc, "checkpoint.pending", json!({"horizon_id":short}));
    assert_eq!(pending["available"], true);
    let entry = &pending["horizons"][0];
    assert_eq!(entry["checkpoint"], 20);
    assert_eq!(entry["final"], true);
    assert_eq!(entry["passed"].as_array().unwrap().len(), 1);
    assert_eq!(entry["goals"], json!([]));
    assert_eq!(entry["adherence"]["scored"], 0);
    assert!(entry["adherence"]["green_percent"].is_null());
    assert_eq!(good(&mut rpc, "checkpoint.reviews", json!({})), json!([]));

    // The final checkpoint ends it; the review has no decisions.
    let ended = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r","horizon_id":short,"checkpoint":20,"horizon_decision":"end"}),
    );
    assert_eq!(ended["changed"]["horizons"][0]["ended_on"], "2031-05-09");
    assert_eq!(ended["changed"]["goals"], json!([]));
    assert_eq!(
        good(&mut rpc, "checkpoint.pending", json!({}))["horizons"],
        json!([])
    );
    let all = good(&mut rpc, "report.horizons", json!({"include_ended":true}));
    assert_eq!(all.as_array().unwrap().len(), 2);
    // The empty horizon is removed: only the horizon id is deleted.
    let removed = good(&mut rpc, "horizon.remove", json!({"op_id":"rm","id":open}));
    assert_eq!(removed["changed"]["deleted"], json!([open]));
    bad(
        &mut rpc,
        "horizon.get",
        json!({"id":open}),
        "not_found",
        None,
    );
}

// ------------------------------------------------------------------ open-ended

#[test]
fn open_ended_horizons_renew_edit_and_report() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-04-01T12:00:00+05:00");
    let fixed = add_horizon(&mut rpc, "f", "Fixed", "2031-04-01", Some(40));
    let open = add_horizon(&mut rpc, "o", "Open", "2031-04-01", None);
    let quran = project(&mut rpc, "Quran");
    for (op, horizon) in [("g1", &fixed), ("g2", &open)] {
        good(
            &mut rpc,
            "goal.add",
            json!({"op_id":op,"horizon_id":horizon,"project_id":quran,"period":"day","target":30}),
        );
    }
    drop(rpc);

    // Day 106: the open horizon's checkpoint 100 is due, 200 is next.
    let mut rpc = Session::open(&h, "2031-07-15T12:00:00+05:00");
    let get = good(&mut rpc, "horizon.get", json!({"id":open}));
    let checkpoints: Vec<_> = get["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["checkpoint"].clone(),
                c["date"].clone(),
                c["final"].clone(),
            )
        })
        .collect();
    assert_eq!(
        checkpoints,
        [
            (json!(100), json!("2031-07-09"), json!(false)),
            (json!(200), json!("2031-10-17"), json!(false)),
        ]
    );
    assert_eq!(get["due"].as_array().unwrap().len(), 1);
    assert_eq!(get["horizon"]["next_checkpoint"]["checkpoint"], 200);
    assert_eq!(get["horizon"]["next_checkpoint"]["final"], false);
    assert!(get["horizon"]["length_days"].is_null());

    // An open-ended horizon never reaches a final checkpoint.
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r1","horizon_id":open,"checkpoint":100,"horizon_decision":"renew"}),
        "validation",
        Some("horizon_decision"),
    );
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r1b","horizon_id":open,"checkpoint":100,"horizon_decision":"end"}),
        "validation",
        Some("horizon_decision"),
    );
    let review = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r1c","horizon_id":open,"checkpoint":100,"note":"Halfway"}),
    );
    assert_eq!(review["changed"]["checkpoint_reviews"][0]["final"], false);
    assert_eq!(
        review["changed"]["horizons"],
        json!([]),
        "the horizon stays open"
    );
    let get = good(&mut rpc, "horizon.get", json!({"id":open}));
    assert_eq!(get["due"], json!([]));
    assert_eq!(get["horizon"]["next_checkpoint"]["checkpoint"], 200);
    assert!(get["horizon"]["ended_on"].is_null());

    // Block and All read an open-ended horizon: Block 2 runs 100 days past today.
    let block = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":open,"range":"block"}),
    );
    assert_eq!(block["range"]["label"], "Block 2: 10 Jul–17 Oct 2031");
    assert_eq!(block["from"], "2031-07-10");
    assert_eq!(block["to"], "2031-10-17");
    assert_eq!(
        block["range"]["prev"],
        json!({"from":"2031-04-01","to":"2031-07-09"})
    );
    assert!(block["range"]["next"].is_null());
    assert!(
        block["checkpoints"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["final"] == false)
    );
    assert_eq!(
        block["checkpoints"][0]["review_id"],
        review["changed"]["checkpoint_reviews"][0]["id"]
    );
    let all = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":open,"range":"all"}),
    );
    assert_eq!(all["from"], "2031-04-01");
    assert_eq!(
        all["to"], "2031-07-15",
        "the span of an open horizon ends today"
    );
    assert!(all["range"]["prev"].is_null() && all["range"]["next"].is_null());
    assert_eq!(all["horizon"]["next_checkpoint"]["final"], false);

    // Editing between open-ended and fixed recomputes checkpoints and keeps reviews.
    let edit = |rpc: &mut Session, op: &str, length: Value| {
        good(
            rpc,
            "horizon.edit",
            json!({"op_id":op,"id":open,"length_days":length}),
        );
        good(rpc, "horizon.get", json!({"id":open}))["checkpoints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["checkpoint"].as_u64().unwrap(),
                    c["final"].as_bool().unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        edit(&mut rpc, "e1", json!(150)),
        [(100, false), (150, true)]
    );
    let get = good(&mut rpc, "horizon.get", json!({"id":open}));
    assert_eq!(
        get["checkpoints"][0]["review_id"],
        review["changed"]["checkpoint_reviews"][0]["id"]
    );
    assert_eq!(get["horizon"]["length_days"], 150);
    assert_eq!(
        edit(&mut rpc, "e2", Value::Null),
        [(100, false), (200, false)]
    );
    let get = good(&mut rpc, "horizon.get", json!({"id":open}));
    assert!(get["horizon"]["length_days"].is_null());
    assert_eq!(
        get["checkpoints"][0]["review_id"],
        review["changed"]["checkpoint_reviews"][0]["id"]
    );

    // A fixed horizon renews into an open-ended one with renew_open.
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r3","horizon_id":fixed,"checkpoint":40,"horizon_decision":"renew",
               "renew_open":true,"renew_length_days":50}),
        "validation",
        Some("renew_length_days"),
    );
    bad(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r3b","horizon_id":fixed,"checkpoint":40,"horizon_decision":"end",
               "renew_open":true}),
        "validation",
        None,
    );
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r2","horizon_id":fixed,"checkpoint":20}),
    );
    let renewed = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r4","horizon_id":fixed,"checkpoint":40,"horizon_decision":"renew",
               "renew_open":true}),
    );
    let horizons = renewed["changed"]["horizons"].as_array().unwrap();
    assert_eq!(horizons[0]["ended_on"], "2031-05-10");
    let successor = &horizons[1];
    assert!(successor["length_days"].is_null(), "{successor}");
    assert_eq!(successor["start_day"], "2031-05-11");
    assert_eq!(successor["name"], "Fixed");
    let successor_id = successor["id"].as_str().unwrap().to_owned();
    let get = good(&mut rpc, "horizon.get", json!({"id":successor_id}));
    assert_eq!(get["goals"].as_array().unwrap().len(), 1);
    assert!(get["horizon"]["next_checkpoint"]["final"] == false);
    // The review keeps the open choice: renew_length_days null means open.
    assert!(renewed["changed"]["checkpoint_reviews"][0]["renew_length_days"].is_null());
    // checkpoint.edit can only record; null still reads as open-ended.
    let edited = good(
        &mut rpc,
        "checkpoint.edit",
        json!({"op_id":"ce","id":renewed["changed"]["checkpoint_reviews"][0]["id"],
               "renew_length_days":null}),
    );
    assert!(edited["changed"]["checkpoint_reviews"][0]["renew_length_days"].is_null());
}

// ------------------------------------------------------------ archived projects

#[test]
fn archived_projects_stay_on_horizons_and_keep_counting() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, EARLY);
    let hz = add_horizon(&mut rpc, "h", "H", "2031-05-01", Some(100));
    let other = add_horizon(&mut rpc, "h2", "Other", "2031-05-01", Some(100));
    let quran = project(&mut rpc, "Quran");
    let lit = project(&mut rpc, "Lit");
    let only = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"a","horizon_id":hz,"project_id":quran,"period":"day","target":30}),
    );
    let both = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"b","horizon_id":hz,"include":[{"project_id":quran},{"project_id":lit}],
               "period":"week","target":100}),
    );
    let all_work = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"c","horizon_id":hz,"all_work":true,"period":"week","target":100}),
    );
    let except = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"d","horizon_id":hz,"all_work":true,"exclude":[{"project_id":quran}],
               "period":"week","target":100}),
    );
    drop(rpc);

    let mut rpc = Session::open(&h, NOW);
    log(&mut rpc, &quran, "2031-05-13", 40);
    log(&mut rpc, &lit, "2031-05-13", 25);
    let value = |rpc: &mut Session, goal: &str| goal_of(rpc, "", goal)["progress"]["value"].clone();
    assert_eq!(value(&mut rpc, &both), 65.0);
    good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"arch","id":quran,"archived":true}),
    );

    // Where Counts name the archived project, its sessions still count; a goal
    // whose only project it is pauses; the rest are unaffected.
    assert_eq!(value(&mut rpc, &both), 65.0);
    assert_eq!(value(&mut rpc, &all_work), 65.0);
    assert_eq!(value(&mut rpc, &except), 25.0, "Except still excludes it");
    let paused = goal_of(&mut rpc, "", &only);
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["paused_project"]["name"], "Quran");
    assert_eq!(paused["progress"]["state"], "paused");
    assert_eq!(paused["needs_counts"], false);
    assert_eq!(goal_of(&mut rpc, "", &both)["paused"], false);
    assert_eq!(
        goal_of(&mut rpc, "", &except)["counts_text"],
        "All work except Quran"
    );
    let day = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":hz,"range":"day","anchor":"2031-05-13"}),
    );
    assert_eq!(day["minutes"], 65);
    assert_eq!(day["sessions"].as_array().unwrap().len(), 2);

    // The archived project is still on the horizon's list (and can be added to
    // another): the list is the horizon's own, not filtered by archive.
    assert_eq!(project_names(&mut rpc, &hz), ["Quran", "Lit"]);
    good(
        &mut rpc,
        "horizon.project_add",
        json!({"op_id":"pa","horizon_id":other,"project_id":quran}),
    );
    assert_eq!(project_names(&mut rpc, &other), ["Quran"]);

    // The removal preview names the goals counting it, and the one left empty.
    let preview = good(
        &mut rpc,
        "horizon.project_remove",
        json!({"horizon_id":hz,"project_id":quran,"preview":true}),
    );
    let previewed: Vec<_> = preview["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].clone())
        .collect();
    assert_eq!(previewed, [json!(only), json!(both)]);
    assert_eq!(preview["left_empty"], json!([only]));
    let removed = good(
        &mut rpc,
        "horizon.project_remove",
        json!({"op_id":"pr","horizon_id":hz,"project_id":quran}),
    );
    assert_eq!(removed["changed"]["goals"].as_array().unwrap().len(), 2);
    let emptied = goal_of(&mut rpc, "", &only);
    assert_eq!(emptied["needs_counts"], true);
    assert_eq!(emptied["paused"], false);
    assert_eq!(emptied["scope"]["none"], true);
    assert_eq!(goal_of(&mut rpc, "", &both)["counts_text"], "Counts: Lit");
    assert_eq!(value(&mut rpc, &both), 25.0, "from the current period on");
    assert_eq!(project_names(&mut rpc, &hz), ["Lit"]);
    bad(
        &mut rpc,
        "horizon.project_remove",
        json!({"op_id":"pr2","horizon_id":hz,"project_id":quran}),
        "validation",
        Some("project_id"),
    );
    // The removed goals' history keeps the archived project's minutes.
    let week = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":hz,"range":"day","anchor":"2031-05-13"}),
    );
    assert_eq!(week["minutes"], 65, "the all-work goal still counts it");
    // Unarchiving does not put it back on the list or repair the empty goal.
    good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"unarch","id":quran,"archived":false}),
    );
    assert_eq!(project_names(&mut rpc, &hz), ["Lit"]);
    assert_eq!(goal_of(&mut rpc, "", &only)["needs_counts"], true);
    assert_eq!(goal_of(&mut rpc, "", &only)["paused"], false);
    // Giving the goal Counts again brings the project back to the list.
    good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"fix","id":only,"include":[{"project_id":quran}]}),
    );
    assert_eq!(project_names(&mut rpc, &hz), ["Lit", "Quran"]);
    assert_eq!(goal_of(&mut rpc, "", &only)["needs_counts"], false);
}

// ------------------------------------------------------- checkpoint decisions

#[test]
fn checkpoint_decisions_reject_bad_goals_tiers_and_duplicates() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-04-01T12:00:00+05:00");
    let hz = add_horizon(&mut rpc, "h", "H", "2031-04-01", Some(40));
    let other = add_horizon(&mut rpc, "o", "Other", "2031-04-01", Some(40));
    let quran = project(&mut rpc, "Quran");
    let mine = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g1","horizon_id":hz,"kind":"growth","project_id":quran,"period":"day",
               "floor":10,"target":30,"ceiling":100}),
    );
    let theirs = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g2","horizon_id":other,"project_id":quran,"period":"day","target":30}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    let review = |rpc: &mut Session, op: &str, decisions: Value| {
        rpc.request(
            "checkpoint.review",
            json!({"op_id":op,"horizon_id":hz,"checkpoint":20,"decisions":decisions}),
        )
    };
    let kind = |r: &Value| {
        r["error"]["data"]["kind"]
            .as_str()
            .unwrap_or("ok")
            .to_owned()
    };

    assert_eq!(
        kind(&review(
            &mut rpc,
            "e1",
            json!([{"goal_id":"nope","decision":"keep"}])
        )),
        "not_found"
    );
    assert_eq!(
        kind(&review(
            &mut rpc,
            "e2",
            json!([{"goal_id":theirs,"decision":"keep"}])
        )),
        "not_found"
    );
    assert_eq!(
        kind(&review(
            &mut rpc,
            "e3",
            json!([{"goal_id":mine,"decision":"keep"},{"goal_id":mine,"decision":"end"}])
        )),
        "validation",
        "a goal is decided once"
    );
    // Invalid tiers: floor above target, ceiling below target, no target,
    // a zero or negative target; tiers on anything but adjust.
    for (n, tiers) in [
        json!({"floor":50,"target":30}),
        json!({"target":30,"ceiling":20}),
        json!({"floor":10}),
        json!({"target":0}),
        json!({"target":-5}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut decision = json!({"goal_id":mine,"decision":"adjust"});
        decision
            .as_object_mut()
            .unwrap()
            .extend(tiers.as_object().unwrap().clone());
        let r = review(&mut rpc, &format!("t{n}"), json!([decision]));
        assert_eq!(kind(&r), "validation", "{tiers}: {r}");
    }
    for decision in ["end", "replace"] {
        let r = review(
            &mut rpc,
            &format!("x{decision}"),
            json!([{"goal_id":mine,"decision":decision,"target":40}]),
        );
        assert_eq!(kind(&r), "validation", "{decision}: {r}");
    }
    // None of the failures recorded anything or touched the goal.
    assert_eq!(
        good(&mut rpc, "checkpoint.reviews", json!({"horizon_id":hz})),
        json!([])
    );
    let live = goal_of(&mut rpc, "", &mine);
    assert_eq!(
        (live["floor"].clone(), live["target"].clone()),
        (json!(10.0), json!(30.0))
    );
    assert!(live["ends_on"].is_null());
    // The same decision then succeeds, and the checkpoint is no longer due.
    let ok = review(
        &mut rpc,
        "ok",
        json!([{"goal_id":mine,"decision":"adjust","floor":15,"target":40}]),
    );
    assert_eq!(kind(&ok), "ok", "{ok}");
    let again = review(&mut rpc, "again", json!([]));
    assert_eq!(
        kind(&again),
        "validation",
        "a reviewed checkpoint is not due again"
    );
    // A decision on a goal that has since ended takes only keep or a tierless adjust.
    good(&mut rpc, "goal.end", json!({"op_id":"ge","id":mine}));
    let ended = |rpc: &mut Session, op: &str, d: Value| {
        rpc.request(
            "checkpoint.review",
            json!({"op_id":op,"horizon_id":hz,"checkpoint":40,"horizon_decision":"end",
                   "decisions":[d]}),
        )
    };
    assert_eq!(
        kind(&ended(
            &mut rpc,
            "n1",
            json!({"goal_id":mine,"decision":"end"})
        )),
        "validation"
    );
    assert_eq!(
        kind(&ended(
            &mut rpc,
            "n2",
            json!({"goal_id":mine,"decision":"adjust","target":50})
        )),
        "validation"
    );
    assert_eq!(
        kind(&ended(
            &mut rpc,
            "n3",
            json!({"goal_id":mine,"decision":"keep"})
        )),
        "ok"
    );
}

#[test]
fn adjust_applies_from_the_current_period_and_history_keeps_old_tiers() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, EARLY);
    let hz = add_horizon(&mut rpc, "h", "H", "2031-05-01", Some(40));
    let quran = project(&mut rpc, "Quran");
    let mut ids = Vec::new();
    for (op, period, target) in [("gd", "day", 30), ("gw", "week", 100), ("gm", "month", 400)] {
        ids.push(added(
            &mut rpc,
            "goal.add",
            "goals",
            json!({"op_id":op,"horizon_id":hz,"project_id":quran,"period":period,"target":target}),
        ));
    }
    drop(rpc);
    // Tuesday 2 June: checkpoint 20 (20 May) is overdue, 40 (9 June) is not due.
    let mut rpc = Session::open(&h, "2031-06-03T12:00:00+05:00");
    let renewed = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r","horizon_id":hz,"checkpoint":20,"decisions":[
            {"goal_id":ids[0],"decision":"adjust","target":60},
            {"goal_id":ids[1],"decision":"adjust","target":200},
            {"goal_id":ids[2],"decision":"adjust","target":800}]}),
    );
    assert_eq!(renewed["changed"]["goals"].as_array().unwrap().len(), 3);
    let series = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":hz,"range":"custom","from":"2031-05-01","to":"2031-06-03"}),
    );
    let periods = |id: &str| -> Vec<(String, f64)> {
        series["goals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == id)
            .unwrap()["periods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["from"].as_str().unwrap().to_owned(),
                    p["target"].as_f64().unwrap(),
                )
            })
            .collect()
    };
    let day = periods(&ids[0]);
    assert_eq!(day.len(), 34);
    assert_eq!(day[32], ("2031-06-02".into(), 30.0));
    assert_eq!(
        day[33],
        ("2031-06-03".into(), 60.0),
        "today is the current period"
    );
    let week = periods(&ids[1]);
    let last: Vec<_> = week.iter().rev().take(2).cloned().collect();
    assert_eq!(
        last,
        [("2031-06-02".into(), 200.0), ("2031-05-26".into(), 100.0)],
        "the week containing today takes the new target; the one before keeps 100"
    );
    let month = periods(&ids[2]);
    assert_eq!(
        month,
        [("2031-05-01".into(), 400.0), ("2031-06-01".into(), 800.0)]
    );
    // The goals themselves hold the new tiers.
    assert_eq!(goal_of(&mut rpc, "", &ids[2])["target"], 800.0);
}

// ------------------------------------------------------------ renew and remove

#[test]
fn renew_copies_goals_mid_period_and_remove_keeps_sessions_projects_and_tasks() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-04-01T12:00:00+05:00");
    let hz = add_horizon(&mut rpc, "h", "Season", "2031-04-01", Some(40));
    let quran = project(&mut rpc, "Quran");
    let work = project(&mut rpc, "Work");
    let item = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"it","title":"Read","block":"fajr","project_id":quran}),
    );
    let mut goals = Vec::new();
    for (op, period, extra) in [
        ("gd", "day", json!({"project_id":quran})),
        ("gw", "week", json!({"project_id":quran})),
        (
            "gm",
            "month",
            json!({"all_work":true,"exclude":[{"project_id":work}]}),
        ),
    ] {
        let mut params = json!({"op_id":op,"horizon_id":hz,"period":period,"target":30});
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        goals.push(added(&mut rpc, "goal.add", "goals", params));
    }
    drop(rpc);

    let mut rpc = Session::open(&h, NOW);
    log(&mut rpc, &quran, "2031-04-05", 30);
    log(&mut rpc, &work, "2031-04-06", 20);
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r20","horizon_id":hz,"checkpoint":20}),
    );
    // The last day is Saturday 10 May: the successor begins on Sunday 11 May,
    // inside a week and a month.
    let renewed = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r40","horizon_id":hz,"checkpoint":40,"horizon_decision":"renew"}),
    );
    let successor = renewed["changed"]["horizons"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(renewed["changed"]["horizons"][1]["start_day"], "2031-05-11");
    assert_eq!(renewed["changed"]["horizons"][1]["length_days"], 40);
    let copies = good(&mut rpc, "horizon.get", json!({"id":successor}));
    let copies: Vec<_> = copies["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["period"].as_str().unwrap().to_owned(),
                g["starts_on"].as_str().unwrap().to_owned(),
                g["counts_text"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        copies,
        [
            ("day".into(), "2031-05-11".into(), "Counts: Quran".into()),
            ("week".into(), "2031-05-12".into(), "Counts: Quran".into()),
            (
                "month".into(),
                "2031-06-01".into(),
                "All work except Work".into()
            ),
        ],
        "a week or month goal starts on the first period start on or after Day 1"
    );
    // The projects list is copied, then independent of the original.
    assert_eq!(
        project_names(&mut rpc, &successor),
        project_names(&mut rpc, &hz)
    );
    let extra = project(&mut rpc, "Extra");
    good(
        &mut rpc,
        "horizon.project_add",
        json!({"op_id":"pa","horizon_id":successor,"project_id":extra}),
    );
    assert!(project_names(&mut rpc, &successor).contains(&"Extra".to_owned()));
    assert!(!project_names(&mut rpc, &hz).contains(&"Extra".to_owned()));
    let successor_goals: Vec<String> =
        good(&mut rpc, "horizon.get", json!({"id":successor}))["goals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["id"].as_str().unwrap().to_owned())
            .collect();
    let reviews: Vec<String> = good(&mut rpc, "checkpoint.reviews", json!({"horizon_id":hz}))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(reviews.len(), 2);

    // Remove the original: its goals and reviews go; the rest stays.
    let removed = good(&mut rpc, "horizon.remove", json!({"op_id":"rm","id":hz}));
    let deleted: Vec<String> = removed["changed"]["deleted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_str().unwrap().to_owned())
        .collect();
    // (The reviews are in `deleted` too by the protocol: see the ignored test below.)
    for id in goals.iter().chain([&hz]) {
        assert!(deleted.contains(id), "{id} should be deleted: {deleted:?}");
    }
    for id in [&quran, &work, &item, &successor] {
        assert!(!deleted.contains(id), "{id} must stay");
    }
    for id in &successor_goals {
        assert!(!deleted.contains(id), "the successor's goal {id} must stay");
    }
    bad(&mut rpc, "horizon.get", json!({"id":hz}), "not_found", None);
    assert_eq!(good(&mut rpc, "checkpoint.reviews", json!({})), json!([]));
    let names: Vec<_> = good(&mut rpc, "projects.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names.len(), 3);
    assert_eq!(
        good(&mut rpc, "items.list", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let sessions = good(
        &mut rpc,
        "sessions.list",
        json!({"days":90,"with_note":false}),
    );
    assert_eq!(sessions["rows"].as_array().unwrap().len(), 2);
    // The successor is untouched: still three goals, Day 4 and its own list.
    let successor_get = good(&mut rpc, "horizon.get", json!({"id":successor}));
    assert_eq!(successor_get["goals"].as_array().unwrap().len(), 3);
    assert_eq!(successor_get["horizon"]["day"], 4);
    assert_eq!(project_names(&mut rpc, &successor), ["Quran", "Extra"]);
    // The removed horizon was the renewal's source: removing the successor works too.
    good(
        &mut rpc,
        "horizon.remove",
        json!({"op_id":"rm2","id":successor}),
    );
    assert_eq!(
        good(&mut rpc, "horizon.list", json!({"include_ended":true})),
        json!([])
    );
}

/// `horizon.remove` deletes the horizon's reviews and says so in `changed.deleted`
/// (docs/protocol-v1.md:144).
#[test]
fn horizon_remove_deletes_its_reviews() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-04-01T12:00:00+05:00");
    let hz = add_horizon(&mut rpc, "h", "Season", "2031-04-01", Some(40));
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    let review = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r20","horizon_id":hz,"checkpoint":20}),
    );
    let review_id = review["changed"]["checkpoint_reviews"][0]["id"].clone();
    let removed = good(&mut rpc, "horizon.remove", json!({"op_id":"rm","id":hz}));
    let deleted = removed["changed"]["deleted"].as_array().unwrap();
    assert!(deleted.contains(&review_id), "{deleted:?}");
}

// ------------------------------------------------------- report.series inputs

#[test]
fn report_series_rejects_bad_combinations_and_clamps_the_rest() {
    let w = super::horizon_series::world();
    let mut rpc = Session::open(&w.harness, NOW);
    let q = &w.quran_h;
    let fut = add_horizon(&mut rpc, "fut", "Future", "2031-06-01", Some(30));
    let gone = add_horizon(&mut rpc, "gone", "Gone", "2031-06-01", Some(30));
    good(&mut rpc, "horizon.remove", json!({"op_id":"rm","id":gone}));

    // (params, kind, field)
    let cases: Vec<(Value, &str, Option<&str>)> = vec![
        (
            json!({"horizon_id":q,"range":"day","show_by":"week"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"day","show_by":"day"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"week","show_by":"month"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"week","show_by":"hour"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"month","show_by":"month"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"block","show_by":"hour"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"all","show_by":"hour"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"range":"all","anchor":"2031-05-20"}),
            "validation",
            Some("anchor"),
        ),
        (
            json!({"horizon_id":q,"range":"custom","anchor":"2031-05-20","from":"2031-05-01","to":"2031-05-02"}),
            "validation",
            Some("anchor"),
        ),
        (
            json!({"horizon_id":q,"range":"custom","from":"2031-05-20","to":"2031-05-10"}),
            "validation",
            Some("to"),
        ),
        (
            json!({"horizon_id":q,"range":"custom","from":"2031-05-20"}),
            "validation",
            Some("from"),
        ),
        (
            json!({"horizon_id":q,"range":"week","from":"2031-05-01","to":"2031-05-02"}),
            "validation",
            Some("from"),
        ),
        (
            json!({"horizon_id":q,"range":"day","interval":"week"}),
            "validation",
            Some("interval"),
        ),
        (
            json!({"horizon_id":q,"anchor":"2031-05-01"}),
            "validation",
            Some("anchor"),
        ),
        (
            json!({"horizon_id":q,"show_by":"day"}),
            "validation",
            Some("show_by"),
        ),
        (
            json!({"horizon_id":q,"from":"2031-05-01"}),
            "validation",
            None,
        ),
        (
            json!({"horizon_id":q,"range":"year"}),
            "validation",
            Some("params"),
        ),
        (
            json!({"horizon_id":"missing","range":"all"}),
            "not_found",
            None,
        ),
        (json!({"horizon_id":gone,"range":"all"}), "not_found", None),
    ];
    for (params, kind, field) in cases {
        let r = rpc.request("report.series", params.clone());
        assert_eq!(r["error"]["data"]["kind"], kind, "{params}: {r}");
        if let Some(field) = field {
            assert_eq!(r["error"]["data"]["field"], field, "{params}: {r}");
        }
    }

    // An anchor outside the horizon resolves into its span instead of failing.
    let before = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":q,"range":"week","anchor":"2031-01-01"}),
    );
    assert_eq!(before["from"], "2031-05-01", "clipped to Day 1");
    assert_eq!(before["to"], "2031-05-04");
    assert!(before["range"]["prev"].is_null());
    let after = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":q,"range":"day","anchor":"2032-01-01"}),
    );
    assert_eq!(
        (&after["from"], &after["to"]),
        (&json!("2031-05-14"), &json!("2031-05-14"))
    );
    assert!(after["range"]["next"].is_null(), "today is the last day");
    // A custom range entirely after today is clipped to today.
    let custom = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":q,"range":"custom","from":"2031-05-20","to":"2031-05-22"}),
    );
    assert_eq!(
        (&custom["from"], &custom["to"]),
        (&json!("2031-05-14"), &json!("2031-05-14"))
    );
    assert_eq!(custom["minutes"], 20);

    // A horizon that has not begun: its ranges sit on Day 1 and read nothing.
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"gf","horizon_id":fut,"project_id":w.quran,"period":"day","target":30}),
    );
    for range in ["day", "week", "month", "block", "all"] {
        let s = good(
            &mut rpc,
            "report.series",
            json!({"horizon_id":fut,"range":range}),
        );
        assert_eq!(s["from"], "2031-06-01", "{range}");
        assert_eq!(s["minutes"], 0, "{range}");
        for p in s["periods"].as_array().unwrap() {
            assert!(p["colour"].is_null(), "{range}: {p}");
            assert_eq!(p["over"], false);
        }
        assert_eq!(s["days"], json!([]), "{range}");
    }
    let week = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":fut,"range":"week"}),
    );
    // After today a period has its goals' tiers but no minutes.
    assert!(week["periods"][0]["minutes"].is_null(), "{week}");
    assert_eq!(week["periods"][0]["target"], 30.0);
}

// ----------------------------------------------------------- week colour ties

#[test]
fn a_week_without_week_goals_takes_its_most_common_day_colour_and_ties_take_the_worse() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, "2031-04-28T12:00:00+05:00");
    let tie = add_horizon(&mut rpc, "t", "Ties", "2031-04-28", None);
    let with_goal = add_horizon(&mut rpc, "w", "WithWeek", "2031-04-28", None);
    let quran = project(&mut rpc, "Quran");
    let health = project(&mut rpc, "Health");
    let day_goal = |op: &str, horizon: &str, project: &str| {
        json!({"op_id":op,"horizon_id":horizon,"project_id":project,"period":"day",
               "floor":15,"target":60})
    };
    good(&mut rpc, "goal.add", day_goal("d1", &tie, &quran));
    good(&mut rpc, "goal.add", day_goal("d2", &with_goal, &health));
    // A week goal on the second horizon that every week meets.
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"wk","horizon_id":with_goal,"project_id":health,"period":"week","target":10}),
    );
    drop(rpc);

    let mut rpc = Session::open(&h, NOW);
    // Week 1 (28 Apr to 4 May): 3 green, 3 yellow, 1 red. Week 2 (5 to 11 May):
    // 3 green, 3 red, 1 yellow. Same minutes feed both horizons.
    let minutes = [60, 60, 60, 30, 30, 30, 0, 60, 60, 60, 0, 0, 0, 30];
    for (n, m) in minutes.iter().enumerate() {
        if *m == 0 {
            continue;
        }
        let day = format!("2031-{}", chrono_day(n));
        for p in [&quran, &health] {
            log(&mut rpc, p, &day, *m);
        }
    }
    let weeks = |rpc: &mut Session, horizon: &str| -> Vec<Value> {
        let s = good(
            rpc,
            "report.series",
            json!({"horizon_id":horizon,"range":"custom","from":"2031-04-28","to":"2031-05-11",
                   "show_by":"week"}),
        );
        s["periods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["colour"].clone())
            .collect()
    };
    // green 3 / yellow 3: the worse (yellow); green 3 / red 3: red.
    assert_eq!(weeks(&mut rpc, &tie), [json!("yellow"), json!("red")]);
    // With a week goal, the worst state of the week goals decides: both met.
    assert_eq!(
        weeks(&mut rpc, &with_goal),
        [json!("green"), json!("green")]
    );
    // The day colours behind the first week are what the test above assumes.
    let days = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":tie,"range":"custom","from":"2031-04-28","to":"2031-05-11"}),
    );
    let colours: Vec<_> = days["periods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["colour"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        colours,
        [
            "green", "green", "green", "yellow", "yellow", "yellow", "red", "green", "green",
            "green", "red", "red", "red", "yellow"
        ]
    );
}

/// `MM-DD` of the n-th day from 28 April 2031.
fn chrono_day(n: usize) -> String {
    let (month, day) = if n < 3 { (4, 28 + n) } else { (5, n - 2) };
    format!("{month:02}-{day:02}")
}

// --------------------------------------------------------------------- streak

fn streak_on(rpc: &mut Session, date: &str) -> Value {
    good(rpc, "day.get", json!({"date":date}))["horizon"]["streak"].clone()
}

#[test]
fn the_streak_stops_at_a_gap_between_horizons_and_restarts_after_it() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, EARLY);
    // A runs 1 to 10 May; nothing runs 11 and 12 May; B starts 13 May.
    let a = add_horizon(&mut rpc, "a", "A", "2031-05-01", Some(10));
    let b = add_horizon(&mut rpc, "b", "B", "2031-05-13", None);
    let quran = project(&mut rpc, "Quran");
    for (op, horizon) in [("ga", &a), ("gb", &b)] {
        good(
            &mut rpc,
            "goal.add",
            json!({"op_id":op,"horizon_id":horizon,"project_id":quran,"period":"day","target":30}),
        );
    }
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    for day in 1..=10 {
        log(&mut rpc, &quran, &format!("2031-05-{day:02}"), 30);
    }
    log(&mut rpc, &quran, "2031-05-13", 30);
    // Past its last day A awaits its final review (those days would be
    // skipped); ending it on its last day makes 11 and 12 May a gap.
    good(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"end-a","id":a,"ended_on":"2031-05-10"}),
    );

    // Across A's end: its last day (a green "today") closes ten days.
    assert_eq!(streak_on(&mut rpc, "2031-05-10"), 10);
    assert_eq!(streak_on(&mut rpc, "2031-05-09"), 9);
    // Days no horizon runs: 0.
    assert_eq!(streak_on(&mut rpc, "2031-05-11"), 0);
    assert_eq!(streak_on(&mut rpc, "2031-05-12"), 0);
    let gap = good(&mut rpc, "day.get", json!({"date":"2031-05-12"}));
    assert!(gap["horizon"]["colour"].is_null());
    // B's first day: A's ten days are cut off by the gap, so only today counts.
    assert_eq!(streak_on(&mut rpc, "2031-05-13"), 1);
    // Today (14 May) has no work yet: red never breaks it, but nothing is added.
    assert_eq!(streak_on(&mut rpc, "2031-05-14"), 1);
    assert_eq!(good(&mut rpc, "status.get", json!({}))["streak"], 1);
    // Ended A shows its own last streak on the Reports card.
    let cards = good(&mut rpc, "report.horizons", json!({"include_ended":true}));
    assert_eq!(cards.as_array().unwrap().len(), 2);
}

#[test]
fn the_streak_continues_across_a_renewal_and_stops_at_an_early_end() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, EARLY);
    let r = add_horizon(&mut rpc, "r", "R", "2031-05-01", Some(6));
    let quran = project(&mut rpc, "Quran");
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":r,"project_id":quran,"period":"day","target":30}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    for day in 1..=13 {
        // 4 May is the only red day.
        if day != 4 {
            log(&mut rpc, &quran, &format!("2031-05-{day:02}"), 30);
        }
    }
    // Days 5 and 6 of R (5, 6 May) are green; 4 May red cut it: nothing before counts.
    assert_eq!(streak_on(&mut rpc, "2031-05-06"), 2);
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r3","horizon_id":r,"checkpoint":3}),
    );
    let renewed = good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r6","horizon_id":r,"checkpoint":6,"horizon_decision":"renew",
               "renew_length_days":100}),
    );
    assert_eq!(renewed["changed"]["horizons"][1]["start_day"], "2031-05-07");
    // 5 May to 13 May are green across R and its successor; today adds nothing yet.
    assert_eq!(streak_on(&mut rpc, "2031-05-14"), 9);
    assert_eq!(good(&mut rpc, "status.get", json!({}))["streak"], 9);
    // The day the renewal begins: the earlier days of R still count.
    assert_eq!(streak_on(&mut rpc, "2031-05-07"), 3);
    // Ending the successor early leaves later days outside any horizon.
    let successor = renewed["changed"]["horizons"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    good(
        &mut rpc,
        "horizon.end",
        json!({"op_id":"end","id":successor,"ended_on":"2031-05-10"}),
    );
    assert_eq!(streak_on(&mut rpc, "2031-05-10"), 6);
    assert_eq!(streak_on(&mut rpc, "2031-05-14"), 0);
}

#[test]
fn a_fixed_horizon_past_its_last_day_stops_counting_until_its_final_review() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, EARLY);
    // Six days, 1 to 6 May; today is 14 May and no review has ended it.
    let r = add_horizon(&mut rpc, "r", "R", "2031-05-01", Some(6));
    let quran = project(&mut rpc, "Quran");
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","horizon_id":r,"project_id":quran,"period":"day","target":30}),
    );
    drop(rpc);
    let mut rpc = Session::open(&h, NOW);
    for day in 1..=13 {
        log(&mut rpc, &quran, &format!("2031-05-{day:02}"), 30);
    }
    // Day N stays at the length and the final review is due.
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["horizons"][0]["day"], 6);
    assert_eq!(status["horizons"][0]["final_review_due"], true);
    // The days after Day 6 have no colour and neither break nor extend the
    // streak: it stays the six green days.
    assert!(status["day_colour"].is_null());
    assert_eq!(status["streak"], 6);
    assert_eq!(streak_on(&mut rpc, "2031-05-06"), 6);
    assert_eq!(streak_on(&mut rpc, "2031-05-10"), 6);
    let day = good(&mut rpc, "report.day", json!({"day":"2031-05-10"}));
    let horizon = &day["horizons"][0];
    assert_eq!(
        (
            &horizon["running"],
            &horizon["colour"],
            &horizon["day"],
            &horizon["final_review_due"]
        ),
        (&json!(false), &Value::Null, &json!(6), &json!(true))
    );
    // The strip dims those days.
    let series = good(
        &mut rpc,
        "report.series",
        json!({"horizon_id":r,"from":"2031-05-05","to":"2031-05-14"}),
    );
    let strip: Vec<_> = series["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["running"].clone(), d["colour"].clone()))
        .collect();
    let green = (json!(true), json!("green"));
    assert_eq!(strip[..2], [green.clone(), green]);
    assert!(strip[2..].iter().all(|d| *d == (json!(false), Value::Null)));
    assert_eq!(strip.len(), 10);
    // The Reports card reads its last day.
    let card = &good(&mut rpc, "report.horizons", json!({}))[0];
    assert_eq!(
        (&card["colour"], &card["streak"]),
        (&json!("green"), &json!(6))
    );
    assert_eq!(card["horizon"]["final_review_due"], true);
    // The final review ends it on Day 6: the later days are a gap.
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r3","horizon_id":r,"checkpoint":3}),
    );
    good(
        &mut rpc,
        "checkpoint.review",
        json!({"op_id":"r6","horizon_id":r,"checkpoint":6,"horizon_decision":"end"}),
    );
    let status = good(&mut rpc, "status.get", json!({}));
    assert_eq!(status["streak"], 0);
    assert_eq!(status["horizons"], json!([]));
}
