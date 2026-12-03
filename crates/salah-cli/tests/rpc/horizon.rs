//! Horizon slice 1.1a: routine goals plan the routine, score only its days and
//! end with it; projects excluded from all work; outcome-test tasks.
use super::{
    DATE, Harness, NOW, Session,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn day_row<'a>(day: &'a Value, id: &str) -> &'a Value {
    day["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap())
        .find(|i| i["id"] == id)
        .unwrap()
}

#[test]
fn a_routine_day_goal_plans_its_target_and_scores_only_scheduled_days() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let routine = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"r","title":"Quran after Fajr","project_id":quran,"block":"fajr",
               "repeat":"weekly","weekdays":["mon","wed","fri"],"planned_minutes":20}),
    );
    let added_goal = good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g","item_id":routine,"period":"day","floor":15,"target":45,"ceiling":90}),
    );
    let goal = added_goal["changed"]["goals"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // One number per routine: the goal's target replaces its own plan.
    assert_eq!(added_goal["changed"]["items"][0]["id"], routine);
    assert!(added_goal["changed"]["items"][0]["planned_minutes"].is_null());
    let day = good(&mut rpc, "day.get", json!({"date":DATE}));
    assert_eq!(day_row(&day, &routine)["planned_minutes"], 45);
    bad(
        &mut rpc,
        "item.edit",
        json!({"op_id":"plan","id":routine,"planned_minutes":30}),
        "validation",
        Some("planned_minutes"),
    );
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"wed","item_id":routine,"minutes":30}),
    );
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(list[0]["progress"]["state"], "yellow");
    drop(rpc);

    // Sunday: no period for the routine; history skips Thursday and Saturday.
    let mut rpc = Session::open(&h, "2031-05-18T12:00:00+05:00");
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(list[0]["progress"]["state"], "none");
    let history = good(
        &mut rpc,
        "goals.history",
        json!({"id":goal,"from":"2031-05-12","to":"2031-05-18"}),
    );
    let days: Vec<_> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["from"].as_str().unwrap(), r["state"].as_str().unwrap()))
        .collect();
    assert_eq!(days, [("2031-05-14", "yellow"), ("2031-05-16", "red")]);
    // A routine turned into a one-time task ends its goals.
    let converted = good(
        &mut rpc,
        "item.edit",
        json!({"op_id":"once","id":routine,"repeat":"none"}),
    );
    assert_eq!(converted["changed"]["goals"][0]["id"], goal);
    assert_eq!(converted["changed"]["goals"][0]["ends_on"], "2031-05-17");
    assert_eq!(good(&mut rpc, "goals.list", json!({})), json!([]));
}

#[test]
fn excluded_projects_leave_all_work_goals_and_totals() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let killing = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"k","name":"KillingTime"}),
    );
    let edited = good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"exclude","id":killing,"in_all_work":false}),
    );
    assert_eq!(edited["changed"]["projects"][0]["in_all_work"], false);
    let walk = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"walk","title":"Walk"}),
    );
    let all = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"all","period":"day","target":60}),
    );
    let limit = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"limit","project_id":killing,"period":"day","direction":"at_most",
               "target":30,"ceiling":60}),
    );
    for (op, params) in [
        ("log-kt", json!({"project_id":killing,"minutes":45})),
        ("log-q", json!({"project_id":quran,"minutes":20})),
        ("log-walk", json!({"item_id":walk,"minutes":10})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        good(&mut rpc, "session.log", params);
    }
    let list = good(&mut rpc, "goals.list", json!({}));
    let progress = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == id)
            .unwrap()["progress"]
            .clone()
    };
    assert_eq!(progress(&all)["value"], 30.0);
    assert_eq!(progress(&all)["state"], "red");
    assert_eq!(progress(&limit)["value"], 45.0);
    assert_eq!(progress(&limit)["state"], "yellow");
    let stats = good(&mut rpc, "stats.get", json!({"days":1}));
    assert_eq!(stats["totals"]["minutes"], 75);
    assert_eq!(stats["totals"]["all_work_minutes"], 30);
    let review = good(&mut rpc, "review.get", json!({"week":"2031-05-12"}));
    assert_eq!(review["summary"]["all_work_minutes"], 30);
    let insights = good(&mut rpc, "insights.get", json!({"days":1}));
    assert_eq!(insights["all_work_minutes"], 30);
    // A new all-work goal was prefilled with the excluded project; the goal
    // keeps its own list when the flag changes (only totals re-read it).
    let goal = |list: &Value, id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == id)
            .unwrap()
            .clone()
    };
    let view = goal(&list, &all);
    assert_eq!(view["scope"]["all_work"], true);
    assert_eq!(view["scope"]["exclude"][0]["id"], killing.as_str());
    assert_eq!(view["scope"]["exclude"][0]["label"], "KillingTime");
    good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"include","id":killing,"in_all_work":true}),
    );
    let stats = good(&mut rpc, "stats.get", json!({"days":1}));
    assert_eq!(stats["totals"]["all_work_minutes"], 75);
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(goal(&list, &all)["progress"]["value"], 30.0);
    // Dropping the exclusion counts every session again.
    good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"none-out","id":all,"exclude":[]}),
    );
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(goal(&list, &all)["progress"]["value"], 75.0);
    assert_eq!(goal(&list, &all)["progress"]["state"], "green");
    assert_eq!(goal(&list, &all)["scope"]["exclude"], json!([]));
}

#[test]
fn only_a_one_time_task_with_a_project_is_an_outcome_test() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let test = good(
        &mut rpc,
        "item.add",
        json!({"op_id":"t","title":"Day 100 test","project_id":quran,"outcome_test":true}),
    );
    let id = test["changed"]["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(test["changed"]["items"][0]["outcome_test"], true);
    for (op, params) in [
        (
            "routine",
            json!({"title":"Drill","project_id":quran,"repeat":"daily","outcome_test":true}),
        ),
        ("loose", json!({"title":"Quiz","outcome_test":true})),
    ] {
        let mut params = params;
        params["op_id"] = json!(op);
        bad(
            &mut rpc,
            "item.add",
            params,
            "validation",
            Some("outcome_test"),
        );
    }
    bad(
        &mut rpc,
        "item.edit",
        json!({"op_id":"detach","id":id,"project_id":null}),
        "validation",
        Some("outcome_test"),
    );
    let cleared = good(
        &mut rpc,
        "item.edit",
        json!({"op_id":"clear","id":id,"outcome_test":false}),
    );
    assert_eq!(cleared["changed"]["items"][0]["outcome_test"], false);
}
