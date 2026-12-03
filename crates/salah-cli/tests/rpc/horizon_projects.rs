//! A horizon's own project list (schema v12): add and remove, the removal
//! preview, goals left with empty Counts, Counts defaulting to the horizon's
//! projects and a Counts entry outside the horizon joining it.
use super::{
    Fixtures, Harness, NOW, Session,
    horizon_clock::add_horizon,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn names(rpc: &mut Session, horizon: &str) -> Vec<String> {
    good(rpc, "horizon.get", json!({"id":horizon}))["horizon"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

fn include_ids(goal: &Value) -> Vec<String> {
    goal["scope"]["include"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect()
}

fn goal(rpc: &mut Session, id: &str) -> Value {
    good(rpc, "goals.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == id)
        .cloned()
        .unwrap()
}

#[test]
fn horizon_projects_are_added_removed_and_feed_goal_counts() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let mut fixtures = Fixtures::default();
    let hz = add_horizon(&mut rpc, "h", "Spiritual", "2031-05-01", None);
    let project = |rpc: &mut Session, op: &str, name: &str| {
        added(
            rpc,
            "project.add",
            "projects",
            json!({"op_id":op,"name":name}),
        )
    };
    let quran = project(&mut rpc, "q", "Quran");
    let literature = project(&mut rpc, "l", "Literature");
    let work = project(&mut rpc, "w", "Work");
    let epic = added(
        &mut rpc,
        "epic.add",
        "epics",
        json!({"op_id":"e","project_id":literature,"name":"Novels"}),
    );

    // No projects yet: a goal must name its Counts or all work.
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g0","horizon_id":hz,"period":"day","target":30,"all_work":false}),
        "validation",
        Some("include"),
    );
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g00","horizon_id":hz,"period":"day","target":30,"all_work":true,
               "include":[{"project_id":quran}]}),
        "validation",
        Some("all_work"),
    );

    // Add: the stored list in position order; a second add is refused.
    let add = fixtures.check(
        "horizon_project_add",
        rpc.request(
            "horizon.project_add",
            json!({"op_id":"pa","horizon_id":hz,"project_id":quran}),
        ),
    );
    assert_eq!(add["changed"]["horizons"][0]["version"], 2);
    good(
        &mut rpc,
        "horizon.project_add",
        json!({"op_id":"pa2","horizon_id":hz,"project_id":literature}),
    );
    bad(
        &mut rpc,
        "horizon.project_add",
        json!({"op_id":"pa3","horizon_id":hz,"project_id":quran}),
        "validation",
        Some("project_id"),
    );
    bad(
        &mut rpc,
        "horizon.project_add",
        json!({"op_id":"pa4","horizon_id":hz,"project_id":"missing"}),
        "not_found",
        None,
    );
    assert_eq!(names(&mut rpc, &hz), ["Quran", "Literature"]);
    let listed = good(&mut rpc, "horizon.get", json!({"id":hz}));
    assert_eq!(listed["horizon"]["projects"][1]["position"], 1);
    assert_eq!(listed["horizon"]["projects"][0]["via_goal_ids"], json!([]));

    // Without include and all_work, Counts default to the horizon's projects.
    let both = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g1","horizon_id":hz,"period":"day","target":60,"all_work":false}),
    );
    // (The scope view lists entries by label.)
    assert_eq!(
        include_ids(&goal(&mut rpc, &both)),
        [literature.clone(), quran.clone()]
    );
    // A Counts entry outside the horizon brings its project onto it.
    let outside = good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g2","horizon_id":hz,"period":"week","target":300,
               "include":[{"project_id":work}]}),
    );
    assert_eq!(outside["changed"]["horizons"][0]["id"], hz.as_str());
    let work_goal = outside["changed"]["goals"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(names(&mut rpc, &hz), ["Quran", "Literature", "Work"]);
    // Counts already on the horizon change nothing there.
    let epic_goal = good(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g3","horizon_id":hz,"period":"month","target":600,
               "include":[{"epic_id":epic}]}),
    );
    assert_eq!(epic_goal["changed"]["horizons"], json!([]));
    let epic_goal = epic_goal["changed"]["goals"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let all_work = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g4","horizon_id":hz,"period":"week","target":900,"all_work":true}),
    );
    let detail = good(&mut rpc, "horizon.get", json!({"id":hz}));
    let via = |name: &str| -> Value {
        detail["horizon"]["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()["via_goal_ids"]
            .clone()
    };
    assert_eq!(via("Literature"), json!([both, epic_goal, all_work]));
    assert_eq!(via("Work"), json!([work_goal, all_work]));

    // The preview names the goals counting Literature (directly or through
    // its epic); the epic goal would be left empty. Nothing changes yet.
    good(
        &mut rpc,
        "session.log",
        json!({"op_id":"s1","project_id":literature,"minutes":40}),
    );
    let preview = fixtures.check(
        "horizon_project_remove_preview",
        rpc.request(
            "horizon.project_remove",
            json!({"horizon_id":hz,"project_id":literature,"preview":true}),
        ),
    );
    let previewed: Vec<_> = preview["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(previewed, [both.clone(), epic_goal.clone()]);
    assert_eq!(preview["left_empty"], json!([epic_goal]));
    assert_eq!(preview["project"]["name"], "Literature");
    assert_eq!(names(&mut rpc, &hz).len(), 3);
    bad(
        &mut rpc,
        "horizon.project_remove",
        json!({"horizon_id":hz,"project_id":literature}),
        "validation",
        Some("op_id"),
    );

    // Remove: Literature leaves the horizon and those goals' Counts from the
    // current period; the epic goal counts nothing and is flagged. No goal
    // or session is deleted; the all-work goal stays all work.
    let removed = fixtures.check(
        "horizon_project_remove",
        rpc.request(
            "horizon.project_remove",
            json!({"op_id":"pr","horizon_id":hz,"project_id":literature}),
        ),
    );
    assert_eq!(removed["changed"]["deleted"], json!([]));
    assert_eq!(removed["changed"]["goals"].as_array().unwrap().len(), 2);
    assert_eq!(names(&mut rpc, &hz), ["Quran", "Work"]);
    let narrowed = goal(&mut rpc, &both);
    assert_eq!(include_ids(&narrowed), std::slice::from_ref(&quran));
    assert_eq!(narrowed["needs_counts"], false);
    assert_eq!(narrowed["progress"]["value"], 0.0);
    let empty = goal(&mut rpc, &epic_goal);
    assert_eq!(empty["needs_counts"], true);
    assert_eq!(empty["scope"]["none"], true);
    assert_eq!(empty["scope"]["all_work"], false);
    assert_eq!(empty["progress"]["value"], 0.0);
    let aw = goal(&mut rpc, &all_work);
    assert_eq!(aw["scope"]["all_work"], true);
    assert_eq!(aw["progress"]["value"], 40.0);
    assert_eq!(
        good(&mut rpc, "goals.list", json!({}))
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        good(
            &mut rpc,
            "sessions.list",
            json!({"days":1,"with_note":false})
        )["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    bad(
        &mut rpc,
        "horizon.project_remove",
        json!({"op_id":"pr2","horizon_id":hz,"project_id":literature}),
        "validation",
        Some("project_id"),
    );
    // An empty goal needs Counts: an exclude-only edit is refused; giving
    // include fixes it and brings that project back onto the horizon.
    bad(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"ge0","id":epic_goal,"exclude":[{"project_id":work}]}),
        "validation",
        Some("include"),
    );
    let fixed = good(
        &mut rpc,
        "goal.edit",
        json!({"op_id":"ge1","id":epic_goal,"include":[{"project_id":literature}]}),
    );
    assert_eq!(fixed["changed"]["goals"][0]["needs_counts"], false);
    assert_eq!(fixed["changed"]["horizons"][0]["id"], hz.as_str());
    assert_eq!(names(&mut rpc, &hz), ["Quran", "Work", "Literature"]);
}

/// Removing a project may narrow a goal onto the rule of another (schema
/// v13's goals_one_per_rule must let it); a new goal on that rule is refused.
#[test]
fn project_removal_may_narrow_two_goals_onto_one_rule() {
    let h = Harness::new();
    let mut rpc = Session::open(&h, NOW);
    let hz = add_horizon(&mut rpc, "h", "Spiritual", "2031-05-01", None);
    let quran = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"q","name":"Quran"}),
    );
    let literature = added(
        &mut rpc,
        "project.add",
        "projects",
        json!({"op_id":"l","name":"Literature"}),
    );
    let both = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g1","horizon_id":hz,"period":"day","target":60,
               "include":[{"project_id":quran},{"project_id":literature}]}),
    );
    let one = added(
        &mut rpc,
        "goal.add",
        "goals",
        json!({"op_id":"g2","horizon_id":hz,"period":"day","target":30,
               "include":[{"project_id":quran}]}),
    );
    good(
        &mut rpc,
        "horizon.project_remove",
        json!({"op_id":"pr","horizon_id":hz,"project_id":literature}),
    );
    assert_eq!(include_ids(&goal(&mut rpc, &both)), [quran.as_str()]);
    assert_eq!(include_ids(&goal(&mut rpc, &one)), [quran.as_str()]);
    bad(
        &mut rpc,
        "goal.add",
        json!({"op_id":"g3","horizon_id":hz,"period":"day","target":20,
               "include":[{"project_id":quran}]}),
        "validation",
        Some("scope"),
    );
}
