//! The horizon through the human CLI alone: the reference configuration,
//! day colours, the streak and the status line.
use super::{Fixture, stderr};
use serde_json::{Value, json};

/// Midday Tashkent time on a day of May 2031.
fn noon(day: u32) -> String {
    format!("2031-05-{day:02}T12:00:00+05:00")
}

impl Fixture {
    fn id_at(&self, now: &str, kind: &str, args: &[&str]) -> String {
        self.json_at(now, args)["changed"][kind][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn log(&self, project: &str, day: u32, minutes: u32) {
        let date = format!("2031-05-{day:02}");
        let minutes = minutes.to_string();
        self.json_at(
            &noon(day + 1),
            &[
                "session",
                "log",
                "--project",
                project,
                "--date",
                &date,
                "--minutes",
                &minutes,
                "--json",
            ],
        );
    }

    fn horizon_day(&self, now: &str, day: u32) -> Value {
        let date = format!("2031-05-{day:02}");
        self.json_at(now, &["day", "--date", &date, "--json"])["horizon"].clone()
    }
}

#[test]
fn the_reference_configuration_is_set_up_and_read_through_the_cli() {
    let f = Fixture::new();
    let now = noon(14);
    for (name, length) in [
        ("Quran 1000", Some("1000")),
        ("Health", None),
        ("Career season", Some("100")),
        ("Family", Some("3650")),
    ] {
        let mut args = vec!["horizon", "add", name, "--start", "2031-06-01", "--json"];
        match length {
            Some(days) => args.extend(["--length", days]),
            None => args.push("--open"),
        }
        let added = f.json_at(&now, &args);
        assert_eq!(added["changed"]["horizons"][0]["block_days"], 100);
    }
    let mut ids = std::collections::HashMap::new();
    for name in [
        "Quran",
        "Literature",
        "Health",
        "Career",
        "Family",
        "KillingTime",
        "Work",
    ] {
        ids.insert(
            name,
            f.id_at(&now, "projects", &["project", "add", name, "--json"]),
        );
    }
    f.json_at(
        &now,
        &[
            "project",
            "edit",
            &ids["KillingTime"],
            "--all-work",
            "false",
            "--json",
        ],
    );
    for (name, horizon, kind) in [
        ("Quran", "Quran 1000", "growth"),
        ("Literature", "Quran 1000", "maintenance"),
        ("Health", "Health", "maintenance"),
        ("Career", "Career season", "growth"),
        ("Family", "Family", "process"),
        ("KillingTime", "Health", "limit"),
        ("Health", "Family", "maintenance"),
    ] {
        let joined = f.json_at(
            &now,
            &[
                "project",
                "attach",
                name,
                "--horizon",
                horizon,
                "--type",
                kind,
                "--json",
            ],
        );
        assert_eq!(
            joined["changed"]["memberships"][0]["joined_on"],
            "2031-06-01"
        );
    }
    f.json_at(
        &now,
        &[
            "horizon",
            "edit",
            "Quran 1000",
            "--outcome",
            "Read classical Arabic",
            "--json",
        ],
    );
    let goal = |args: &[&str]| {
        let mut all = vec!["goal", "add", "--json"];
        all.extend_from_slice(args);
        f.json_at(&now, &all);
    };
    let tiers = [
        ("Quran", "15", "60", Some("150"), "420"),
        ("Literature", "10", "30", Some("60"), "210"),
        ("Health", "10", "30", Some("60"), "210"),
        ("Career", "0", "60", None, "420"),
    ];
    for (name, floor, target, ceiling, week) in tiers {
        let mut day = vec!["--period", "day", "--project", &ids[name], "--floor", floor];
        day.extend(["--target", target]);
        if let Some(ceiling) = ceiling {
            day.extend(["--ceiling", ceiling]);
        }
        goal(&day);
        let mut weekly = vec![
            "--period",
            "week",
            "--project",
            &ids[name],
            "--target",
            week,
        ];
        if name == "Career" {
            weekly.extend(["--ceiling", "900"]);
        }
        goal(&weekly);
    }
    goal(&[
        "--period",
        "month",
        "--project",
        &ids["Family"],
        "--target",
        "600",
    ]);
    goal(&[
        "--period",
        "day",
        "--project",
        &ids["KillingTime"],
        "--direction",
        "at_most",
        "--target",
        "30",
        "--ceiling",
        "60",
    ]);
    let list = f.json_at(&now, &["horizon", "--json"]);
    let summary: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["name"].as_str().unwrap(),
                h["starts_in"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("Quran 1000", 18),
            ("Health", 18),
            ("Career season", 18),
            ("Family", 18)
        ]
    );
    let quran = f.json_at(&now, &["horizon", "show", "Quran 1000", "--json"]);
    assert_eq!(quran["horizon"]["outcome"], "Read classical Arabic");
    assert_eq!(quran["checkpoints"].as_array().unwrap().len(), 10);
    let members: Vec<_> = quran["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["project"]["name"].as_str().unwrap(),
                m["kind"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        members,
        [("Quran", "growth"), ("Literature", "maintenance")]
    );
    let career = f.json_at(&now, &["horizon", "show", "Career season", "--json"]);
    assert_eq!(career["checkpoints"][0]["checkpoint"], 50);
    let family = f.json_at(&now, &["horizon", "show", "Family", "--json"]);
    assert_eq!(family["horizon"]["ends_on"], "2041-05-28");
    let text = String::from_utf8(f.run_at(&now, &["horizon"]).stdout).unwrap();
    assert!(
        text.contains("Quran 1000  from 2031-06-01  starts in 18 days"),
        "{text}"
    );
    let status = String::from_utf8(f.run_at(&now, &["status"]).stdout).unwrap();
    assert!(
        status.contains("next checkpoint: Career season day 50 on 2031-07-20 (in 67 days)"),
        "{status}"
    );
    // Every field and attachment stays editable; deletes leave projects alone.
    let edit = f.json_at(
        &now,
        &["horizon", "edit", "Health", "--length", "50", "--json"],
    );
    assert_eq!(edit["changed"]["horizons"][0]["length_days"], 50);
    let moved = f.json_at(
        &now,
        &[
            "horizon",
            "edit",
            "Health",
            "--start",
            "2031-06-05",
            "--json",
        ],
    );
    assert_eq!(
        moved["changed"]["memberships"][0]["joined_on"],
        "2031-06-05"
    );
    let kind = f.json_at(
        &now,
        &[
            "project",
            "attachment-edit",
            "KillingTime",
            "--horizon",
            "Health",
            "--type",
            "process",
            "--json",
        ],
    );
    assert_eq!(kind["changed"]["memberships"][0]["kind"], "process");
    let leave = f.json_at(
        &now,
        &[
            "project",
            "detach",
            "Health",
            "--horizon",
            "Health",
            "--json",
        ],
    );
    assert_eq!(leave["changed"]["deleted"].as_array().unwrap().len(), 1);
    let removed = f.json_at(
        &now,
        &[
            "project",
            "attachment-remove",
            "KillingTime",
            "--horizon",
            "Health",
            "--json",
        ],
    );
    assert_eq!(removed["changed"]["deleted"].as_array().unwrap().len(), 1);
    let deleted = f.json_at(&now, &["horizon", "delete", "Health", "--json"]);
    assert_eq!(deleted["changed"]["deleted"].as_array().unwrap().len(), 1);
    assert_eq!(
        f.json_at(&now, &["horizon", "list", "--json"])
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        f.json_at(&now, &["project", "list", "--json"])
            .as_array()
            .unwrap()
            .len(),
        7
    );
    let missing = f.run_at(
        &now,
        &[
            "project",
            "join",
            "Nope",
            "--horizon",
            "Family",
            "--type",
            "growth",
        ],
    );
    assert!(!missing.status.success());
    assert!(
        stderr(&missing).contains("no project"),
        "{}",
        stderr(&missing)
    );
    let missing = f.run_at(
        &now,
        &[
            "project",
            "join",
            "Quran",
            "--horizon",
            "Nope",
            "--type",
            "growth",
        ],
    );
    assert!(
        stderr(&missing).contains("no horizon"),
        "{}",
        stderr(&missing)
    );
}

#[test]
fn day_colours_follow_horizon_goals_only_and_red_breaks_the_streak() {
    let f = Fixture::new();
    let now = noon(14);
    f.json_at(
        &now,
        &[
            "horizon",
            "add",
            "Main",
            "--start",
            "2031-05-15",
            "--length",
            "1000",
            "--json",
        ],
    );
    let quran = f.id_at(&now, "projects", &["project", "add", "Quran", "--json"]);
    let limit = f.id_at(
        &now,
        "projects",
        &["project", "add", "KillingTime", "--json"],
    );
    let work = f.id_at(&now, "projects", &["project", "add", "Work", "--json"]);
    f.json_at(
        &now,
        &[
            "project",
            "join",
            &quran,
            "--horizon",
            "Main",
            "--type",
            "growth",
            "--json",
        ],
    );
    f.json_at(
        &now,
        &[
            "project",
            "join",
            &limit,
            "--horizon",
            "Main",
            "--type",
            "limit",
            "--json",
        ],
    );
    for args in [
        vec![
            "--project",
            &quran,
            "--floor",
            "15",
            "--target",
            "60",
            "--ceiling",
            "150",
        ],
        vec![
            "--project",
            &limit,
            "--direction",
            "at_most",
            "--target",
            "30",
            "--ceiling",
            "60",
        ],
        vec!["--project", &work, "--target", "480"],
    ] {
        let mut all = vec!["goal", "add", "--period", "day", "--json"];
        all.extend(args);
        f.json_at(&now, &all);
    }
    // Work is not in the horizon: 0 of 480 minutes never colours a day.
    for (day, quran_minutes, limit_minutes) in [
        (15, 10, 0),  // red
        (16, 30, 0),  // yellow
        (17, 60, 20), // green
        (18, 160, 0), // over
        (19, 60, 45), // yellow from the limit
        (20, 60, 70), // red from the limit
    ] {
        f.log(&quran, day, quran_minutes);
        if limit_minutes > 0 {
            f.log(&limit, day, limit_minutes);
        }
    }
    let at = noon(21);
    let colours: Vec<_> = (15..=20)
        .map(|day| {
            let h = f.horizon_day(&at, day);
            (h["colour"].as_str().unwrap().to_owned(), h["over"] == true)
        })
        .collect();
    let expected = [
        ("red", false),
        ("yellow", false),
        ("green", false),
        ("green", true),
        ("yellow", false),
        ("red", false),
    ];
    assert_eq!(
        colours,
        expected.map(|(c, over)| (c.to_owned(), over)).to_vec()
    );
    // Red on 05-15 breaks; the yellow days 05-16 and 05-19 do not.
    assert_eq!(f.horizon_day(&at, 19)["streak"], 4);
    assert_eq!(f.horizon_day(&at, 20)["streak"], 4);
    assert_eq!(f.horizon_day(&at, 16)["streak"], 1);
    let status = f.json_at(&at, &["status", "--json"]);
    assert_eq!(status["day_colour"], "red");
    assert_eq!(status["streak"], 0, "05-20 was red; today is not over yet");
    assert_eq!(status["horizons"][0]["day"], 7);
    f.json_at(
        &at,
        &[
            "session",
            "log",
            "--project",
            &quran,
            "--minutes",
            "20",
            "--json",
        ],
    );
    let status = f.json_at(&at, &["status", "--json"]);
    assert_eq!(
        (&status["day_colour"], &status["streak"]),
        (&Value::from("yellow"), &Value::from(1))
    );
    let line = String::from_utf8(f.run_at(&at, &["status"]).stdout).unwrap();
    assert!(line.contains("Main Day 7 · yellow · streak 1"), "{line}");
    let day = String::from_utf8(f.run_at(&at, &["day", "--date", "2031-05-18"]).stdout).unwrap();
    assert!(
        day.contains("Main Day 4 · green (over) · streak 3"),
        "{day}"
    );

    let text = String::from_utf8(f.run_at(&at, &["report", "day", "2031-05-20"]).stdout).unwrap();
    assert!(text.contains("KillingTime  (Main limit)  70 min"), "{text}");
    let week = f.json_at(&at, &["report", "week", "2031-05-20", "--json"]);
    assert_eq!(week["week"], "2031-05-19");
    assert_eq!(
        week["available"], false,
        "Day 7: the first week is not over"
    );
    assert_eq!(week["colours"]["red"], 1);
    let text = String::from_utf8(f.run_at(&at, &["report", "week"]).stdout).unwrap();
    assert!(text.starts_with("Week 2031-05-19 – 2031-05-25"), "{text}");
    let gone = f.run_at(&at, &["day", "excuse", "--reason", "sick"]);
    assert!(!gone.status.success(), "excuses are removed");
}

#[test]
fn checkpoints_are_reviewed_and_long_reports_read_through_the_cli() {
    let f = Fixture::new();
    let start = noon(1);
    for (name, length, every) in [("Sprint", "4", "100"), ("Health 20", "20", "7")] {
        f.json_at(
            &start,
            &[
                "horizon",
                "add",
                name,
                "--start",
                "2031-05-01",
                "--length",
                length,
                "--every",
                every,
                "--block-days",
                "7",
                "--json",
            ],
        );
    }
    for name in ["Quran", "Health"] {
        f.json_at(&start, &["project", "add", name, "--json"]);
    }
    for (project, horizon) in [("Quran", "Sprint"), ("Health", "Health 20")] {
        f.json_at(
            &start,
            &[
                "project",
                "join",
                project,
                "--horizon",
                horizon,
                "--type",
                "growth",
                "--json",
            ],
        );
    }
    let now = noon(10);
    let pending = f.json_at(&now, &["checkpoint", "--json"]);
    assert_eq!(pending["horizons"].as_array().unwrap().len(), 2);
    let only = f.json_at(&now, &["checkpoint", "--horizon", "Sprint", "--json"]);
    assert_eq!(only["horizons"].as_array().unwrap().len(), 1);
    let text = f.run_at(&now, &["checkpoint"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains("Sprint  checkpoint day 4 (2031-05-04), final  horizon: renew/end"),
        "{text}"
    );
    let wrong = f.run_at(
        &now,
        &[
            "checkpoint",
            "review",
            "--horizon",
            "Sprint",
            "--decide",
            "Quran=keep",
        ],
    );
    assert!(!wrong.status.success());
    assert!(
        stderr(&wrong).contains("final checkpoint"),
        "{}",
        stderr(&wrong)
    );
    let saved = f.json_at(
        &now,
        &[
            "checkpoint",
            "review",
            "--horizon",
            "Sprint",
            "--decide",
            "Quran=keep:again",
            "--horizon-decision",
            "renew",
            "--renew-length",
            "20",
            "--focus",
            "Quran",
            "--note",
            "First stop",
            "--json",
        ],
    );
    let review = &saved["changed"]["checkpoint_reviews"][0];
    assert_eq!(review["decisions"][0]["note"], "again");
    assert_eq!(review["focus_project"]["name"], "Quran");
    // The final checkpoint keeps Day 4 (2031-05-04) as the last day, however
    // late the review; the successor starts the day after.
    let horizons = saved["changed"]["horizons"].as_array().unwrap();
    assert_eq!(horizons[0]["ended_on"], "2031-05-04");
    assert_eq!(
        (&horizons[1]["start_day"], &horizons[1]["length_days"]),
        (&json!("2031-05-05"), &json!(20))
    );
    let health = f.json_at(
        &now,
        &["checkpoint", "review", "--horizon", "Health 20", "--json"],
    );
    assert_eq!(health["changed"]["checkpoint_reviews"][0]["checkpoint"], 7);
    // The renewed "Sprint" is the running one; its predecessor holds the review.
    assert_eq!(
        f.json_at(
            &now,
            &["checkpoint", "reviews", "--horizon", "Sprint", "--json"]
        ),
        json!([])
    );
    let reviews = f.json_at(&now, &["checkpoint", "reviews", "--json"]);
    assert_eq!(reviews[1]["note"], "First stop");
    let id = reviews[1]["id"].as_str().unwrap();
    let edited = f.json_at(
        &now,
        &[
            "checkpoint",
            "edit",
            &id[..8],
            "--note",
            "Edited",
            "--clear-focus",
            "--json",
        ],
    );
    assert_eq!(edited["changed"]["checkpoint_reviews"][0]["note"], "Edited");
    assert!(edited["changed"]["checkpoint_reviews"][0]["focus_project_id"].is_null());
    let removed = f.json_at(&now, &["checkpoint", "remove", id, "--json"]);
    assert_eq!(removed["changed"]["deleted"][0], id);
    assert_eq!(
        f.json_at(&now, &["checkpoint", "--json"])["available"],
        false
    );

    let month = f.json_at(&now, &["report", "month", "2031-05", "--json"]);
    assert_eq!(month["month"], "2031-05");
    let block = f.json_at(
        &now,
        &["report", "block", "1", "--horizon", "Health 20", "--json"],
    );
    assert_eq!(
        (&block["to"], &block["available"]),
        (&json!("2031-05-07"), &json!(true))
    );
    let horizon = f.json_at(
        &now,
        &["report", "horizon", "--horizon", "Health 20", "--json"],
    );
    assert_eq!(horizon["horizon"]["day"], 10);
    for args in [
        &["report", "month"][..],
        &["report", "block", "--horizon", "Health 20"],
        &["report", "horizon", "--horizon", "Health 20"],
        &["horizon", "show", "Health 20"],
        &["checkpoint", "reviews"],
    ] {
        let out = f.run_at(&now, args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
    }
}
