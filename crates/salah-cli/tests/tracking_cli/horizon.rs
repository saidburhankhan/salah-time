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
    let set = f.json_at(&now, &["horizon", "set", "--start", "2031-06-01", "--json"]);
    assert_eq!(set["changed"]["horizons"][0]["block_days"], 100);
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
    for (name, kind, length) in [
        ("Quran", "growth", Some("1000")),
        ("Literature", "maintenance", None),
        ("Health", "maintenance", None),
        ("Career", "growth", Some("100")),
        ("Family", "process", Some("3650")),
        ("KillingTime", "limit", None),
    ] {
        let mut args = vec!["project", "join", name, "--type", kind, "--json"];
        match length {
            Some(days) => args.extend(["--length", days]),
            None => args.push("--open"),
        }
        let joined = f.json_at(&now, &args);
        assert_eq!(
            joined["changed"]["memberships"][0]["joined_on"],
            "2031-06-01"
        );
    }
    f.json_at(
        &now,
        &[
            "project",
            "membership-edit",
            "Quran",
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
    let overview = f.json_at(&now, &["horizon", "--json"]);
    assert_eq!(overview["horizon"]["starts_in"], 18);
    let members = overview["members"].as_array().unwrap();
    let summary: Vec<_> = members
        .iter()
        .map(|m| {
            (
                m["project"]["name"].as_str().unwrap(),
                m["kind"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("Quran", "growth"),
            ("Literature", "maintenance"),
            ("Health", "maintenance"),
            ("Career", "growth"),
            ("Family", "process"),
            ("KillingTime", "limit")
        ]
    );
    assert_eq!(members[0]["outcome"], "Read classical Arabic");
    assert_eq!(members[0]["checkpoints"].as_array().unwrap().len(), 10);
    assert_eq!(members[3]["checkpoints"][0]["goal_day"], 50);
    assert_eq!(members[4]["ends_on"], "2041-05-28");
    assert!(members[1]["length_days"].is_null());
    let text = f.run_at(&now, &["horizon"]);
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("starts in 18 days"), "{text}");
    assert!(text.contains("Quran  growth  starts 2031-06-01"), "{text}");
    let status = f.run_at(&now, &["status"]);
    let status = String::from_utf8(status.stdout).unwrap();
    assert!(
        status.contains("next checkpoint: Career day 50 on 2031-07-20 (in 67 days)"),
        "{status}"
    );
    // Membership is edited in place and left; an unknown project fails.
    let edit = f.json_at(
        &now,
        &[
            "project",
            "membership-edit",
            "Health",
            "--length",
            "50",
            "--json",
        ],
    );
    assert_eq!(edit["changed"]["memberships"][0]["length_days"], 50);
    let leave = f.json_at(&now, &["project", "leave", "Health", "--json"]);
    assert_eq!(leave["changed"]["deleted"].as_array().unwrap().len(), 1);
    let missing = f.run_at(&now, &["project", "join", "Nope", "--type", "growth"]);
    assert!(!missing.status.success());
    assert!(
        stderr(&missing).contains("no project"),
        "{}",
        stderr(&missing)
    );
}

#[test]
fn day_colours_follow_horizon_goals_only_and_red_breaks_the_streak() {
    let f = Fixture::new();
    let now = noon(14);
    f.json_at(&now, &["horizon", "set", "--start", "2031-05-15", "--json"]);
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
            "project", "join", &quran, "--type", "growth", "--length", "1000", "--json",
        ],
    );
    f.json_at(
        &now,
        &[
            "project", "join", &limit, "--type", "limit", "--open", "--json",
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
    assert_eq!(status["horizon"]["day"], 7);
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
    assert!(
        line.contains("Day 7 · block 1 · yellow · streak 1"),
        "{line}"
    );
    let day = String::from_utf8(f.run_at(&at, &["day", "--date", "2031-05-18"]).stdout).unwrap();
    assert!(
        day.contains("Day 4 · block 1 · green (over) · streak 3"),
        "{day}"
    );

    // Excusing the red 05-20 keeps the streak through it; the work still counts.
    let excused = f.json_at(
        &at,
        &[
            "day",
            "excuse",
            "2031-05-20",
            "--reason",
            "sick",
            "--note",
            "Flu",
            "--json",
        ],
    );
    assert_eq!(excused["changed"]["excused_days"][0]["day"], "2031-05-20");
    let status = f.json_at(&at, &["status", "--json"]);
    assert_eq!(status["streak"], 5);
    let text = String::from_utf8(f.run_at(&at, &["report", "day", "2031-05-20"]).stdout).unwrap();
    assert!(text.contains("excused (sick)"), "{text}");
    assert!(
        text.contains("KillingTime  (limit, goal day 6)  70 min"),
        "{text}"
    );
    let report = f.json_at(&at, &["report", "day", "2031-05-20", "--json"]);
    assert_eq!(report["horizon"]["excused"], true);
    let week = f.json_at(&at, &["report", "week", "2031-05-20", "--json"]);
    assert_eq!(week["week"], "2031-05-19");
    assert_eq!(
        week["available"], false,
        "Day 7: the first week is not over"
    );
    assert_eq!(week["colours"]["excused"], 1);
    let text = String::from_utf8(f.run_at(&at, &["report", "week"]).stdout).unwrap();
    assert!(text.starts_with("Week 2031-05-19 – 2031-05-25"), "{text}");
    f.json_at(&at, &["day", "unexcuse", "2031-05-20", "--json"]);
    assert_eq!(f.json_at(&at, &["status", "--json"])["streak"], 1);
}

#[test]
fn checkpoints_are_reviewed_and_long_reports_read_through_the_cli() {
    let f = Fixture::new();
    let start = noon(1);
    f.json_at(
        &start,
        &[
            "horizon",
            "set",
            "--start",
            "2031-05-01",
            "--block-days",
            "7",
            "--json",
        ],
    );
    for name in ["Quran", "Health"] {
        f.json_at(&start, &["project", "add", name, "--json"]);
    }
    f.json_at(
        &start,
        &[
            "project", "join", "Quran", "--type", "growth", "--length", "4", "--json",
        ],
    );
    f.json_at(
        &start,
        &[
            "project",
            "join",
            "Health",
            "--type",
            "maintenance",
            "--length",
            "20",
            "--every",
            "7",
            "--json",
        ],
    );
    let now = noon(10);
    let pending = f.json_at(&now, &["checkpoint", "--json"]);
    assert_eq!(pending["goals"].as_array().unwrap().len(), 2);
    let text = f.run_at(&now, &["checkpoint"]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    assert!(
        text.contains("Quran  checkpoint day 4 (2031-05-04), final  decide: renew/end/replace"),
        "{text}"
    );
    let wrong = f.run_at(&now, &["checkpoint", "review", "--decide", "Quran=keep"]);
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
            "--decide",
            "Quran=renew:again",
            "--decide",
            "Health=keep",
            "--renew-length",
            "20",
            "--focus",
            "Health",
            "--note",
            "First stop",
            "--json",
        ],
    );
    let review = &saved["changed"]["checkpoint_reviews"][0];
    assert_eq!(review["decisions"].as_array().unwrap().len(), 2);
    assert_eq!(review["decisions"][0]["note"], "again");
    assert_eq!(review["focus_project"]["name"], "Health");
    // The final checkpoint keeps goal day 4 (2031-05-04) as the last day,
    // however late the review; the renewal starts the day after.
    assert_eq!(saved["changed"]["memberships"][0]["left_on"], "2031-05-04");
    let renewed = &saved["changed"]["memberships"][1];
    assert_eq!(
        (&renewed["joined_on"], &renewed["length_days"]),
        (&json!("2031-05-05"), &json!(20))
    );
    let reviews = f.json_at(&now, &["checkpoint", "reviews", "--json"]);
    assert_eq!(reviews[0]["note"], "First stop");
    assert_eq!(
        f.json_at(&now, &["checkpoint", "--json"])["available"],
        false
    );

    let month = f.json_at(&now, &["report", "month", "2031-05", "--json"]);
    assert_eq!(month["month"], "2031-05");
    let block = f.json_at(&now, &["report", "block", "1", "--json"]);
    assert_eq!(
        (&block["to"], &block["available"]),
        (&json!("2031-05-07"), &json!(true))
    );
    let horizon = f.json_at(&now, &["report", "horizon", "--json"]);
    assert_eq!(horizon["horizon"]["day"], 10);
    for args in [
        &["report", "month"][..],
        &["report", "block"],
        &["report", "horizon"],
    ] {
        let out = f.run_at(&now, args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
    }
}
