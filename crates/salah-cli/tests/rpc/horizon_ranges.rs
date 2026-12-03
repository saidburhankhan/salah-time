//! `report.series` by range kind: the server resolves Day / Week / Month /
//! Block / All / Custom at an anchor (clipped to the horizon and today, with
//! prev / next anchors), splits it by Show by and scores each goal per bucket
//! with the same rule as `report.day` (Today = Reports).
use super::{
    Fixtures, NOW, Session,
    horizon_clock::add_horizon,
    horizon_series::world,
    phase2::{added, bad, good},
};
use serde_json::{Value, json};

fn series(rpc: &mut Session, horizon: &str, params: Value) -> Value {
    let mut params = params;
    params["horizon_id"] = json!(horizon);
    good(rpc, "report.series", params)
}

fn range(s: &Value) -> (Value, Value, Value, Value) {
    let r = &s["range"];
    (
        r["from"].clone(),
        r["to"].clone(),
        r["prev"].clone(),
        r["next"].clone(),
    )
}

fn spans(s: &Value) -> Vec<(String, String, bool)> {
    s["periods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["from"].as_str().unwrap().to_owned(),
                p["to"].as_str().unwrap().to_owned(),
                p["partial"].as_bool().unwrap(),
            )
        })
        .collect()
}

fn step(from: &str, to: &str) -> Value {
    json!({"from": from, "to": to})
}

fn span(from: &str, to: &str, partial: bool) -> (String, String, bool) {
    (from.into(), to.into(), partial)
}

#[test]
fn report_series_resolves_each_range_kind_inside_the_horizon() {
    let w = world();
    let mut rpc = Session::open(&w.harness, NOW);
    let q = w.quran_h.clone();

    // Day: today by hour; nothing after today; Day 1 has no previous day.
    let day = series(&mut rpc, &q, json!({"range":"day"}));
    assert_eq!(
        range(&day),
        (
            json!("2031-05-14"),
            json!("2031-05-14"),
            step("2031-05-13", "2031-05-13"),
            json!(null)
        )
    );
    assert_eq!(day["range"]["kind"], "day");
    assert_eq!(day["range"]["label"], "Wed 14 May 2031");
    assert_eq!(day["range"]["show_by"], "hour");
    assert_eq!(day["range"]["allowed_show_by"], json!(["hour"]));
    assert_eq!(day["interval"], "day");
    assert_eq!(day["periods"][0]["label"], "Wed 14 May");
    assert_eq!(day["periods"][0]["partial"], false);
    let first = series(&mut rpc, &q, json!({"range":"day","anchor":"2031-04-01"}));
    assert_eq!(
        range(&first),
        (
            json!("2031-05-01"),
            json!("2031-05-01"),
            json!(null),
            step("2031-05-02", "2031-05-02")
        )
    );
    let later = series(&mut rpc, &q, json!({"range":"day","anchor":"2031-06-01"}));
    assert_eq!(later["range"]["from"], "2031-05-14", "clipped to today");

    // Week: Monday first, clipped to today; the first week starts at Day 1
    // (a Thursday).
    let week = Fixtures::default().check(
        "report_series_range",
        rpc.request("report.series", json!({"horizon_id":q,"range":"week"})),
    );
    assert_eq!(
        range(&week),
        (
            json!("2031-05-12"),
            json!("2031-05-18"),
            step("2031-05-05", "2031-05-11"),
            json!(null)
        )
    );
    assert_eq!(week["range"]["label"], "12–18 May 2031");
    assert_eq!(
        week["periods"].as_array().unwrap().len(),
        7,
        "the whole week"
    );
    assert!(week["periods"][6]["minutes"].is_null());
    assert!(week["periods"][6]["colour"].is_null());
    assert_eq!(week["periods"][6]["target"], 100.0);
    let first = series(&mut rpc, &q, json!({"range":"week","anchor":"2031-05-02"}));
    assert_eq!(
        range(&first),
        (
            json!("2031-05-01"),
            json!("2031-05-04"),
            json!(null),
            step("2031-05-05", "2031-05-11")
        )
    );

    // Month by week: partial weeks at both ends.
    let month = series(&mut rpc, &q, json!({"range":"month","show_by":"week"}));
    assert_eq!(
        range(&month),
        (
            json!("2031-05-01"),
            json!("2031-05-31"),
            json!(null),
            json!(null)
        )
    );
    assert_eq!(month["range"]["label"], "May 2031");
    assert_eq!(month["range"]["allowed_show_by"], json!(["day", "week"]));
    assert_eq!(
        spans(&month),
        [
            span("2031-05-01", "2031-05-04", true),
            span("2031-05-05", "2031-05-11", false),
            span("2031-05-12", "2031-05-18", false),
            span("2031-05-19", "2031-05-25", false),
            span("2031-05-26", "2031-05-31", true),
        ]
    );
    assert_eq!(month["periods"][0]["label"], "1–4 May");

    // Block: blocks of 7 days from Day 1; block 2 holds today.
    let weekly = added(
        &mut rpc,
        "horizon.add",
        "horizons",
        json!({"op_id":"hb","name":"Weekly","start_day":"2031-05-01","length_days":30,"block_days":7}),
    );
    let block = series(&mut rpc, &weekly, json!({"range":"block"}));
    assert_eq!(
        range(&block),
        (
            json!("2031-05-08"),
            json!("2031-05-14"),
            step("2031-05-01", "2031-05-07"),
            json!(null)
        )
    );
    assert_eq!(block["range"]["label"], "Block 2: 8–14 May 2031");
    assert_eq!(block["range"]["show_by"], "week");
    let one = series(
        &mut rpc,
        &weekly,
        json!({"range":"block","anchor":"2031-05-03","show_by":"day"}),
    );
    assert_eq!(
        range(&one),
        (
            json!("2031-05-01"),
            json!("2031-05-07"),
            json!(null),
            step("2031-05-08", "2031-05-14")
        )
    );
    assert_eq!(one["periods"].as_array().unwrap().len(), 7);

    // All: Day 1 through today, no stepping; Custom: clipped to the same.
    let all = series(&mut rpc, &q, json!({"range":"all"}));
    assert_eq!(
        range(&all),
        (
            json!("2031-05-01"),
            json!("2031-05-14"),
            json!(null),
            json!(null)
        )
    );
    assert_eq!(all["range"]["show_by"], "day");
    let custom = series(
        &mut rpc,
        &q,
        json!({"range":"custom","from":"2031-04-01","to":"2031-06-30","show_by":"month"}),
    );
    assert_eq!(
        range(&custom),
        (
            json!("2031-05-01"),
            json!("2031-05-14"),
            json!(null),
            json!(null)
        )
    );
    assert_eq!(custom["periods"][0]["label"], "May 2031");
    assert_eq!(custom["periods"][0]["partial"], true);
    // Custom steps by its own length, kept inside Day 1 .. today.
    let custom = series(
        &mut rpc,
        &q,
        json!({"range":"custom","from":"2031-05-05","to":"2031-05-08"}),
    );
    assert_eq!(
        range(&custom),
        (
            json!("2031-05-05"),
            json!("2031-05-08"),
            step("2031-05-01", "2031-05-04"),
            step("2031-05-09", "2031-05-12")
        )
    );
    let custom = series(
        &mut rpc,
        &q,
        json!({"range":"custom","from":"2031-05-10","to":"2031-05-13"}),
    );
    assert_eq!(custom["range"]["next"], step("2031-05-11", "2031-05-14"));
    // A raw from / to keeps its days and has no range.
    let raw = series(&mut rpc, &q, json!({"from":"2031-05-12","to":"2031-05-18"}));
    assert!(raw["range"].is_null());

    // A horizon ended mid-week stops there.
    let short = add_horizon(&mut rpc, "hs", "Short", "2031-05-01", Some(7));
    let end = series(&mut rpc, &short, json!({"range":"week"}));
    assert_eq!(
        range(&end),
        (
            json!("2031-05-05"),
            json!("2031-05-07"),
            step("2031-05-01", "2031-05-04"),
            json!(null)
        )
    );

    for (params, field) in [
        (json!({"range":"week","show_by":"week"}), "show_by"),
        (json!({"range":"day","show_by":"day"}), "show_by"),
        (json!({"range":"month","show_by":"month"}), "show_by"),
        (json!({"range":"week","interval":"day"}), "interval"),
        (json!({"range":"all","anchor":"2031-05-02"}), "anchor"),
        (
            json!({"range":"week","from":"2031-05-01","to":"2031-05-02"}),
            "from",
        ),
        (json!({"range":"custom","from":"2031-05-01"}), "from"),
        (
            json!({"range":"custom","from":"2031-05-09","to":"2031-05-02"}),
            "to",
        ),
        (
            json!({"show_by":"day","from":"2031-05-01","to":"2031-05-02"}),
            "show_by",
        ),
        (json!({"anchor":"2031-05-01"}), "anchor"),
        (json!({}), "from"),
    ] {
        let mut params = params;
        params["horizon_id"] = json!(q);
        bad(&mut rpc, "report.series", params, "validation", Some(field));
    }
    bad(
        &mut rpc,
        "report.series",
        json!({"horizon_id":q,"range":"year"}),
        "validation",
        None,
    );
}

/// Today = Reports: a day bucket's goal state is `report.day`'s state for
/// that goal on that day; week buckets sum the day goal with its own tier
/// rule (`over` included); days after today have tiers but no value or state.
#[test]
fn goal_buckets_match_report_day_and_sum_by_the_tier_rule() {
    let w = world();
    let mut rpc = Session::open(&w.harness, NOW);
    let q = w.quran_h.clone();
    let month = series(&mut rpc, &q, json!({"range":"month"}));
    let buckets = month["goal_buckets"].as_array().unwrap();
    assert_eq!(buckets.len(), 2);
    let day_goal = &buckets[0];
    assert_eq!(day_goal["label"], "Counts: Quran");
    assert_eq!(month["goals"][0]["counts_text"], "Counts: Quran");
    let points = day_goal["points"].as_array().unwrap();
    assert_eq!(points.len(), 31, "the whole month");
    for point in &points[14..] {
        assert!(
            point["state"].is_null() && point["value"].is_null(),
            "{point}"
        );
        assert_eq!(point["target"], 60.0);
        assert_eq!(point["floor"], 15.0);
    }
    for point in &points[..14] {
        let date = point["from"].as_str().unwrap();
        let report = good(&mut rpc, "report.day", json!({"day":date}));
        let horizon = report["horizons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["id"] == json!(q))
            .unwrap()
            .clone();
        let goal = horizon["goals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == day_goal["goal_id"])
            .unwrap()
            .clone();
        assert_eq!(point["state"], goal["progress"]["state"], "{date}");
        assert_eq!(point["value"], goal["progress"]["value"], "{date}");
        assert_eq!(goal["counts_text"], "Counts: Quran");
    }
    assert_eq!(points[12]["state"], "over");
    assert_eq!(points[11]["state"], "yellow");
    // The week goal on day buckets: its own weeks, the later two ahead.
    let week_goal = buckets[1]["points"].as_array().unwrap();
    assert_eq!(week_goal.len(), 5);
    assert_eq!(week_goal[2]["from"], "2031-05-12");
    assert_eq!(week_goal[2]["to"], "2031-05-18");
    assert_eq!(week_goal[2]["state"], "red");
    assert!(week_goal[3]["state"].is_null());
    assert_eq!(week_goal[3]["target"], 280.0);

    // By week: 30 + 160 + 20 against 3 × (15 / 60 / 150).
    let weeks = series(&mut rpc, &q, json!({"range":"month","show_by":"week"}));
    let last = &weeks["goal_buckets"][0]["points"][2];
    assert_eq!(last["from"], "2031-05-12");
    assert_eq!(last["to"], "2031-05-18");
    assert_eq!(last["value"], 210.0, "scored through today");
    assert_eq!(last["target"], 180.0);
    assert_eq!(last["floor"], 45.0);
    assert_eq!(last["ceiling"], 450.0);
    assert_eq!(last["state"], "green");
    let next = &weeks["goal_buckets"][0]["points"][3];
    assert_eq!(next["target"], 420.0);
    assert_eq!(next["floor"], 105.0);
    assert!(next["value"].is_null() && next["state"].is_null());

    // Days after today (a raw range): floor and target; no minutes, colour,
    // value or state.
    let ahead = series(&mut rpc, &q, json!({"from":"2031-05-12","to":"2031-05-18"}));
    for p in &ahead["periods"].as_array().unwrap()[3..] {
        assert!(p["colour"].is_null());
        assert!(p["minutes"].is_null());
        assert_eq!(p["over"], false);
        assert_eq!(p["target"], 100.0);
        assert_eq!(p["floor"], 55.0);
    }
    let day_points = ahead["goal_buckets"][0]["points"].as_array().unwrap();
    assert_eq!(day_points[2]["state"], "yellow");
    assert!(
        day_points[3..]
            .iter()
            .all(|p| p["state"].is_null() && p["value"].is_null())
    );
    assert_eq!(day_points.last().unwrap()["from"], "2031-05-18");
}
