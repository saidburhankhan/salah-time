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
    // Each goal lives in one horizon and carries its kind; a horizon's
    // projects come from its goals.
    let goal = |horizon: &str, kind: &str, args: &[&str]| {
        let mut all = vec![
            "goal",
            "add",
            "--horizon",
            horizon,
            "--kind",
            kind,
            "--json",
        ];
        all.extend_from_slice(args);
        let added = f.json_at(&now, &all);
        assert_eq!(added["changed"]["goals"][0]["horizon_name"], horizon);
    };
    let tiers = [
        (
            "Quran",
            "Quran 1000",
            "growth",
            "15",
            "60",
            Some("150"),
            "420",
        ),
        (
            "Literature",
            "Quran 1000",
            "maintenance",
            "10",
            "30",
            Some("60"),
            "210",
        ),
        (
            "Health",
            "Health",
            "maintenance",
            "10",
            "30",
            Some("60"),
            "210",
        ),
        ("Career", "Career season", "growth", "0", "60", None, "420"),
    ];
    for (name, horizon, kind, floor, target, ceiling, week) in tiers {
        let mut day = vec!["--period", "day", "--project", &ids[name], "--floor", floor];
        day.extend(["--target", target]);
        if let Some(ceiling) = ceiling {
            day.extend(["--ceiling", ceiling]);
        }
        goal(horizon, kind, &day);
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
        goal(horizon, kind, &weekly);
    }
    // The Health rule also lives in Family, as its own goal.
    goal(
        "Family",
        "maintenance",
        &[
            "--period",
            "week",
            "--project",
            &ids["Health"],
            "--target",
            "150",
        ],
    );
    goal(
        "Family",
        "process",
        &[
            "--period",
            "month",
            "--project",
            &ids["Family"],
            "--target",
            "600",
        ],
    );
    goal(
        "Health",
        "limit",
        &[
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
        ],
    );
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
    let projects: Vec<_> = quran["horizon"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    // In the order the goals brought them onto the horizon.
    assert_eq!(projects, ["Quran", "Literature"]);
    let kinds: Vec<_> = quran["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (g["period"].as_str().unwrap(), g["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("day", "growth"),
            ("week", "growth"),
            ("day", "maintenance"),
            ("week", "maintenance")
        ]
    );
    assert_eq!(quran["horizon"]["goal_count"], 4);
    let shown =
        String::from_utf8(f.run_at(&now, &["horizon", "show", "Quran 1000"]).stdout).unwrap();
    assert!(shown.contains("Literature"), "{shown}");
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
    // Every field stays editable; a delete removes the horizon's goals and
    // leaves projects alone.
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
    assert_eq!(moved["changed"]["horizons"][0]["start_day"], "2031-06-05");
    let goals = |f: &Fixture| {
        f.json_at(&now, &["goal", "list", "--json"])
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(goals(&f), 11);
    let deleted = f.json_at(&now, &["horizon", "delete", "Health", "--json"]);
    assert_eq!(deleted["changed"]["deleted"].as_array().unwrap().len(), 4);
    assert_eq!(goals(&f), 8);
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
            "goal",
            "add",
            "--horizon",
            "Nope",
            "--period",
            "day",
            "--target",
            "5",
        ],
    );
    assert!(!missing.status.success());
    assert!(
        stderr(&missing).contains("no horizon"),
        "{}",
        stderr(&missing)
    );
    for gone in ["join", "attach", "detach", "leave"] {
        assert!(!f.run_at(&now, &["project", gone, "Quran"]).status.success());
    }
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
    // Work's goal lives in a horizon that has not begun.
    f.json_at(
        &now,
        &["horizon", "add", "Later", "--start", "2031-07-01", "--json"],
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
            "--kind",
            "limit",
            "--direction",
            "at_most",
            "--target",
            "30",
            "--ceiling",
            "60",
        ],
        vec!["--project", &work, "--target", "480"],
    ] {
        let horizon = if args[1] == work { "Later" } else { "Main" };
        let mut all = vec![
            "goal",
            "add",
            "--horizon",
            horizon,
            "--period",
            "day",
            "--json",
        ];
        all.extend(args);
        f.json_at(&now, &all);
    }
    // Later has not begun: Work's 0 of 480 minutes never colours a day.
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
    assert!(
        line.contains("Main Day 7 · Later starts in 41 days · yellow · streak 1"),
        "{line}"
    );
    let day = String::from_utf8(f.run_at(&at, &["day", "--date", "2031-05-18"]).stdout).unwrap();
    assert!(
        day.contains("Main Day 4 · Later starts in 44 days · green (over) · streak 3"),
        "{day}"
    );

    let text = String::from_utf8(f.run_at(&at, &["report", "day", "2031-05-20"]).stdout).unwrap();
    assert!(
        text.contains("[limit]")
            && text.contains("KillingTime  day  at most — / 30 / 60 minutes  (70 so far, red)"),
        "{text}"
    );
    assert!(
        text.contains("Later  starts in 42 days · no colour"),
        "{text}"
    );
    // Main is the only running horizon, so --horizon may be left out.
    let week = f.json_at(&at, &["report", "week", "--anchor", "2031-05-20", "--json"]);
    assert_eq!(
        (
            &week["horizon"]["name"],
            &week["range"]["from"],
            &week["range"]["label"]
        ),
        (
            &json!("Main"),
            &json!("2031-05-19"),
            &json!("19–25 May 2031")
        )
    );
    assert_eq!(week["days"][1]["colour"], "red");
    let text = String::from_utf8(f.run_at(&at, &["report", "week"]).stdout).unwrap();
    assert!(text.starts_with("Main  19–25 May 2031  by day"), "{text}");
    assert!(text.contains("  Tue 20 May  130 min  red"), "{text}");
    let hours = f.json_at(&at, &["report", "day", "--json"]);
    assert_eq!(hours["day"], "2031-05-21");
    let cards = String::from_utf8(f.run_at(&at, &["report", "horizons"]).stdout).unwrap();
    assert!(cards.contains("streak"), "{cards}");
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
                "goal",
                "add",
                "--horizon",
                horizon,
                "--kind",
                "growth",
                "--include",
                project,
                "--period",
                "day",
                "--floor",
                "10",
                "--target",
                "30",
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

    // Sprint and Health 20 both run: the series reports need --horizon.
    let none = f.run_at(&now, &["report", "month"]);
    assert!(!none.status.success());
    assert!(
        stderr(&none).contains("more than one horizon runs; pass --horizon (Sprint, Health 20)"),
        "{}",
        stderr(&none)
    );
    let month = f.json_at(
        &now,
        &["report", "month", "--horizon", "Health 20", "--json"],
    );
    assert_eq!(
        (&month["range"]["kind"], &month["range"]["label"]),
        (&json!("month"), &json!("May 2031"))
    );
    let block = f.json_at(
        &now,
        &[
            "report",
            "block",
            "--horizon",
            "Health 20",
            "--anchor",
            "2031-05-03",
            "--by",
            "day",
            "--json",
        ],
    );
    assert_eq!(
        (&block["range"]["to"], &block["range"]["show_by"]),
        (&json!("2031-05-07"), &json!("day"))
    );
    let custom = f.json_at(
        &now,
        &[
            "report",
            "custom",
            "--horizon",
            "Health 20",
            "--from",
            "2031-05-02",
            "--to",
            "2031-05-04",
            "--json",
        ],
    );
    assert_eq!(custom["periods"].as_array().unwrap().len(), 3);
    let all = f.json_at(&now, &["report", "all", "--horizon", "Health 20", "--json"]);
    assert_eq!(all["horizon"]["day"], 10);
    let wrong = f.run_at(
        &now,
        &["report", "week", "--horizon", "Health 20", "--by", "month"],
    );
    assert!(!wrong.status.success(), "the server checks show_by");
    for args in [
        &["report", "month", "--horizon", "Health 20"][..],
        &["report", "block", "--horizon", "Health 20"],
        &["report", "all", "--horizon", "Health 20"],
        &["report", "horizons", "--ended"],
        &["horizon", "show", "Health 20"],
        &["checkpoint", "reviews"],
    ] {
        let out = f.run_at(&now, args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn horizon_projects_are_added_previewed_and_removed_through_the_cli() {
    let f = Fixture::new();
    f.json(&[
        "horizon",
        "add",
        "Spiritual",
        "--start",
        "2031-05-01",
        "--json",
    ]);
    for name in ["Quran", "Literature"] {
        f.json(&["project", "add", name, "--json"]);
        f.json(&["horizon", "project", "add", "Spiritual", name, "--json"]);
    }
    // A goal without --include or --all-work counts the horizon's projects.
    f.json(&[
        "goal",
        "add",
        "--horizon",
        "Spiritual",
        "--period",
        "day",
        "--target",
        "60",
        "--json",
    ]);
    let shown = f.run(&["horizon", "show", "Spiritual"]);
    let text = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(text.contains("projects: Quran, Literature"), "{text}");
    assert!(text.contains("Literature + Quran"), "{text}");
    // Without --yes: only the preview.
    let preview = f.run(&["horizon", "project", "remove", "Spiritual", "Quran"]);
    let text = String::from_utf8_lossy(&preview.stdout).into_owned();
    assert!(preview.status.success(), "{}", stderr(&preview));
    assert!(
        text.contains("Removing Quran takes it out of 1 goal(s); 0 left with empty Counts")
            && text.contains("--yes"),
        "{text}"
    );
    let kept = f.json(&["horizon", "show", "Spiritual", "--json"]);
    assert_eq!(kept["horizon"]["projects"].as_array().unwrap().len(), 2);
    let removed = f.json(&[
        "horizon",
        "project",
        "remove",
        "Spiritual",
        "Quran",
        "--yes",
        "--json",
    ]);
    assert_eq!(removed["changed"]["goals"][0]["scope_label"], "Literature");
    let after = f.json(&["horizon", "show", "Spiritual", "--json"]);
    assert_eq!(after["horizon"]["projects"][0]["name"], "Literature");
    assert_eq!(after["horizon"]["projects"].as_array().unwrap().len(), 1);
    // Removing the last project leaves the goal flagged, not all work.
    f.json(&[
        "horizon",
        "project",
        "remove",
        "Spiritual",
        "Literature",
        "--yes",
        "--json",
    ]);
    let listed = f.run(&["goal", "list"]);
    let text = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(text.contains("Nothing yet (choose its Counts)"), "{text}");
}
