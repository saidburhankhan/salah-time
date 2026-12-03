//! Goals choose what they count: include and exclude lists (schema v10).
use super::{
    Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn project(rpc: &mut Session, op: &str, name: &str) -> String {
    added(
        rpc,
        "project.add",
        "projects",
        json!({"op_id":op,"name":name}),
    )
}

fn log(rpc: &mut Session, op: &str, mut params: Value) {
    params["op_id"] = json!(op);
    good(rpc, "session.log", params);
}

fn goal(list: &Value, id: &str) -> Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == id)
        .unwrap_or_else(|| panic!("no goal {id} in {list}"))
        .clone()
}

fn labels(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|t| t["label"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn include_lists_count_each_session_once_and_excludes_remove_work() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = project(&mut rpc, "q", "Quran");
    let literature = project(&mut rpc, "l", "Literature");
    let work = project(&mut rpc, "w", "Work");
    let killing = project(&mut rpc, "k", "KillingTime");
    let tafsir = added(
        &mut rpc,
        "epic.add",
        "epics",
        json!({"op_id":"e","project_id":quran,"name":"Tafsir"}),
    );
    // "Spiritual" = Quran + Literature (+ Quran's own epic: still counted once).
    let spiritual = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"spiritual","period":"day","floor":45,"target":90,"ceiling":180,
               "include":[{"project_id":quran},{"project_id":literature},{"epic_id":tafsir}]}),
    );
    let except = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"except","period":"day","target":60,
               "exclude":[{"project_id":work},{"project_id":killing}]}),
    );
    log(&mut rpc, "tafsir", json!({"epic_id":tafsir,"minutes":20}));
    log(
        &mut rpc,
        "lit",
        json!({"project_id":literature,"minutes":15}),
    );
    log(&mut rpc, "work", json!({"project_id":work,"minutes":100}));
    log(&mut rpc, "kill", json!({"project_id":killing,"minutes":30}));
    let walk = added(
        &mut rpc,
        "item.add",
        "items",
        json!({"op_id":"walk","title":"Walk"}),
    );
    log(&mut rpc, "loose", json!({"item_id":walk,"minutes":5}));
    let list = good(&mut rpc, "goals.list", json!({}));
    let s = goal(&list, &spiritual);
    assert_eq!(s["progress"]["value"], 35.0);
    assert_eq!(s["progress"]["state"], "red");
    assert_eq!(s["scope"]["all_work"], false);
    assert_eq!(labels(&s["scope"]["include"]).len(), 3);
    assert!(s["project_id"].is_null() && s["epic_id"].is_null());
    let e = goal(&list, &except);
    assert_eq!(e["progress"]["value"], 40.0);
    assert_eq!(e["scope"]["all_work"], true);
    assert_eq!(labels(&e["scope"]["exclude"]), ["KillingTime", "Work"]);
    assert!(e["scope_label"].is_null());

    // Same scope set (order-insensitive), period and measure: rejected.
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"twice","period":"day","target":10,
               "include":[{"epic_id":tafsir},{"project_id":literature},{"project_id":quran}]}),
        "validation",
        Some("scope"),
    );
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"except-2","period":"day","target":10,
               "exclude":[{"project_id":killing},{"project_id":work}]}),
        "validation",
        Some("scope"),
    );
    // Another period, measure or set is another rule.
    good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"week","period":"week","target":10,
               "include":[{"project_id":quran},{"project_id":literature}]}),
    );
    // A target cannot be both counted and excluded; entries name one target.
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"both","period":"month","target":10,
               "include":[{"project_id":quran}],"exclude":[{"project_id":quran}]}),
        "validation",
        Some("exclude"),
    );
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"two","period":"month","target":10,
               "include":[{"project_id":quran,"epic_id":tafsir}]}),
        "validation",
        Some("include"),
    );
    // An edit into an existing rule's scope is rejected too.
    let week_lit = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"week-lit","period":"week","target":10,"project_id":literature}),
    );
    bad(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"clash","id":week_lit,"include":[{"project_id":quran},{"project_id":literature}]}),
        "validation",
        Some("scope"),
    );
}

#[test]
fn new_all_work_goals_are_prefilled_with_projects_excluded_from_all_work() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let killing = project(&mut rpc, "k", "KillingTime");
    project(&mut rpc, "q", "Quran");
    good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"out","id":killing,"in_all_work":false}),
    );
    let prefilled = good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"all","period":"day","target":60}),
    );
    let view = &prefilled["changed"]["goals"][0];
    assert_eq!(labels(&view["scope"]["exclude"]), ["KillingTime"]);
    assert_eq!(view["scope"]["all_work"], true);
    // Explicit `exclude: []` is truly all work (another scope set).
    let truly = good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"truly","period":"day","target":60,"exclude":[]}),
    );
    assert_eq!(truly["changed"]["goals"][0]["scope"]["exclude"], json!([]));
    log(&mut rpc, "kill", json!({"project_id":killing,"minutes":30}));
    let list = good(&mut rpc, "goals.list", json!({}));
    let id = |v: &Value| v["changed"]["goals"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(goal(&list, &id(&prefilled))["progress"]["value"], 0.0);
    assert_eq!(goal(&list, &id(&truly))["progress"]["value"], 30.0);
}

#[test]
fn a_scope_edit_applies_from_the_current_period_and_past_periods_keep_theirs() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = project(&mut rpc, "q", "Quran");
    let literature = project(&mut rpc, "l", "Literature");
    let g = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g","period":"day","target":30,"project_id":quran}),
    );
    log(&mut rpc, "q1", json!({"project_id":quran,"minutes":20}));
    log(
        &mut rpc,
        "l1",
        json!({"project_id":literature,"minutes":20}),
    );
    let mut rpc = Session::open(&h, "2031-05-15T09:30:00+05:00");
    log(&mut rpc, "q2", json!({"project_id":quran,"minutes":20}));
    log(
        &mut rpc,
        "l2",
        json!({"project_id":literature,"minutes":20}),
    );
    let edited = good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"widen","id":g,"include":[{"project_id":quran},{"project_id":literature}]}),
    );
    let view = &edited["changed"]["goals"][0];
    assert_eq!(view["version"], 2);
    assert_eq!(view["target"], 30.0, "tiers stay");
    assert_eq!(view["scope_label"], "Literature + Quran");
    assert_eq!(view["scope"]["shared"], true);
    assert!(view["project_id"].is_null());
    assert_eq!(view["progress"]["value"], 40.0);
    let history = good(
        &mut rpc,
        "goals.history",
        json!({"id":g,"from":"2031-05-14","to":"2031-05-15"}),
    );
    assert_eq!(history[0]["value"], 20.0);
    assert_eq!(history[0]["state"], "red");
    assert_eq!(labels(&history[0]["scope"]["include"]), ["Quran"]);
    assert_eq!(history[0]["scope"]["shared"], false);
    assert_eq!(history[1]["value"], 40.0);
    assert!(history[1].get("scope").is_none());
    // Each row says what its own period counted.
    assert_eq!(history[0]["counts_text"], "Counts: Quran");
    assert_eq!(history[1]["counts_text"], "Counts: Literature + Quran");
    // Yesterday's view keeps the scope it had.
    let past = good(&mut rpc, "goals.list", json!({"at":"2031-05-14"}));
    assert_eq!(goal(&past, &g)["project_id"], quran.as_str());
    assert_eq!(goal(&past, &g)["progress"]["value"], 20.0);
    // A tier and a removal in one edit; then back to all work.
    let both = good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"narrow","id":g,"target":15,"include":[{"project_id":literature}]}),
    );
    assert_eq!(both["changed"]["goals"][0]["target"], 15.0);
    assert_eq!(both["changed"]["goals"][0]["progress"]["value"], 20.0);
    let all = good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"all","id":g,"include":[]}),
    );
    assert_eq!(all["changed"]["goals"][0]["scope"]["all_work"], true);
    assert_eq!(all["changed"]["goals"][0]["progress"]["value"], 40.0);
    bad(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"nothing","id":g}),
        "validation",
        Some("target"),
    );
}

#[test]
fn a_multi_project_goal_lives_in_one_horizon_and_colours_a_day_once() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let quran = project(&mut rpc, "q", "Quran");
    let literature = project(&mut rpc, "l", "Literature");
    let work = project(&mut rpc, "w", "Work");
    let spiritual_h = add_horizon(&mut rpc, "h1", "Quran 1000", "2031-05-01", None);
    let reading_h = add_horizon(&mut rpc, "h2", "Reading", "2031-05-01", None);
    let spiritual = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g","horizon_id":spiritual_h,"period":"day","floor":10,"target":60,
               "include":[{"project_id":quran},{"project_id":literature},{"project_id":work}]}),
    );
    log(&mut rpc, "log-q", json!({"project_id":quran,"minutes":20}));
    // Yellow once: the day has one scoring goal, whatever its projects.
    let day = good(&mut rpc, "day.get", json!({"date":"2031-05-14"}));
    assert_eq!(day["horizon"]["colour"], "yellow");
    let report = good(&mut rpc, "report.day", json!({"day":"2031-05-14"}));
    let horizons = report["horizons"].as_array().unwrap();
    assert_eq!(horizons.len(), 2);
    let goals = horizons[0]["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 1);
    assert_eq!(goals[0]["id"], spiritual.as_str());
    assert_eq!(goals[0]["scope"]["include"].as_array().unwrap().len(), 3);
    assert_eq!(goals[0]["scope"]["shared"], true);
    assert_eq!(horizons[0]["colour"], "yellow");
    // The goal appears in its own horizon only.
    assert_eq!(horizons[1]["goals"], json!([]));
    assert!(horizons[1]["colour"].is_null());
    // Its horizon's projects come from its Counts list.
    let detail = good(&mut rpc, "horizon.get", json!({"id":spiritual_h}));
    let names: Vec<_> = detail["horizon"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Literature", "Quran", "Work"]);
    let yellow = |rpc: &mut Session, id: &str, range: &str| {
        let r = good(
            rpc,
            "report.series",
            json!({"horizon_id":id,"range":range,"anchor":"2031-05-12"}),
        );
        let days = r["days"].as_array().unwrap().clone();
        (days.iter().filter(|d| d["colour"] == "yellow").count(), r)
    };
    assert_eq!(yellow(&mut rpc, &spiritual_h, "week").0, 1);
    let (n, report) = yellow(&mut rpc, &spiritual_h, "block");
    assert_eq!(n, 1, "{report}");
    let (n, other) = yellow(&mut rpc, &reading_h, "block");
    assert_eq!(n, 0, "{other}");
    assert_eq!(other["goals"], json!([]));
    // Paused only when every included project is paused.
    good(
        &mut rpc,
        "project.edit",
        json!({"op_id":"pause-q","id":quran,"archived":true}),
    );
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(goal(&list, &spiritual)["paused"], false);
    for (op, p) in [("pause-l", &literature), ("pause-w", &work)] {
        good(
            &mut rpc,
            "project.edit",
            json!({"op_id":op,"id":p,"archived":true}),
        );
    }
    let list = good(&mut rpc, "goals.list", json!({}));
    assert_eq!(goal(&list, &spiritual)["paused"], true);
    assert_eq!(goal(&list, &spiritual)["progress"]["state"], "paused");
}
