//! Short human renderings of protocol results. `--json` prints the result
//! itself; these are for people at a terminal.

use serde_json::Value;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

/// The first eight characters of an id, enough to type back as a prefix.
fn short(value: &Value) -> &str {
    let id = text(value);
    id.get(..8).unwrap_or(id)
}

fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// One line per entity a mutation wrote.
pub fn mutation(result: &Value) -> String {
    let changed = &result["changed"];
    let mut lines = Vec::new();
    lines.extend(rows(&changed["goals"]).iter().map(goal_line));
    for review in rows(&changed["reviews"]) {
        lines.push(format!("Saved review for {}", text(&review["week"])));
    }
    for item in rows(&changed["items"]) {
        let when = if item["backlog"].as_bool() == Some(true) {
            "backlog".to_owned()
        } else {
            format!(
                "{} after {}",
                text(&item["schedule_text"]),
                text(&item["block"])
            )
        };
        lines.push(format!(
            "item {}  {}  ({when})",
            short(&item["id"]),
            text(&item["title"]),
        ));
    }
    for session in rows(&changed["sessions"]) {
        let minutes = match (&session["minutes"], session["running"].as_bool()) {
            (_, Some(true)) => "running".to_owned(),
            (Value::Number(minutes), _) => format!("{minutes} min"),
            _ => "ticked".to_owned(),
        };
        lines.push(format!("session {}  {minutes}", short(&session["id"])));
    }
    lines.extend(rows(&changed["resources"]).iter().map(resource_line));
    for (kind, list) in [
        ("project", &changed["projects"]),
        ("epic", &changed["epics"]),
        ("tag", &changed["tags"]),
        ("metric", &changed["metrics"]),
    ] {
        for row in rows(list) {
            lines.push(format!(
                "{kind} {}  {}",
                short(&row["id"]),
                text(&row["name"])
            ));
        }
    }
    for h in rows(&changed["horizons"]) {
        let ended = h["ended_on"]
            .as_str()
            .map(|e| format!("  ended {e}"))
            .unwrap_or_default();
        lines.push(format!(
            "horizon {}  {}  Day 1 {}  {}  {}{ended}",
            short(&h["id"]),
            text(&h["name"]),
            text(&h["start_day"]),
            length(&h["length_days"]),
            every(&h["checkpoint_every"]),
        ));
    }
    for m in rows(&changed["memberships"]) {
        let state = if m["left_on"].is_null() {
            format!("from {}", text(&m["joined_on"]))
        } else {
            format!("{} – {}", text(&m["joined_on"]), text(&m["left_on"]))
        };
        lines.push(format!(
            "attached {}  horizon {}  {}  {state}",
            short(&m["id"]),
            short(&m["horizon_id"]),
            text(&m["kind"]),
        ));
    }
    for r in rows(&changed["checkpoint_reviews"]) {
        lines.push(review_head(r));
        lines.extend(rows(&r["decisions"]).iter().map(decision_line));
        if let Some(name) = r["focus_project"]["name"].as_str() {
            lines.push(format!("  focus: {name}"));
        }
    }
    for mark in rows(&changed["marks"]) {
        let state = if mark["deleted_at"].is_null() {
            "marked"
        } else {
            "unmarked"
        };
        lines.push(format!(
            "{} {}  {state}",
            text(&mark["prayer"]),
            text(&mark["day"])
        ));
    }
    for id in rows(&changed["deleted"]) {
        lines.push(format!("removed {}", short(id)));
    }
    if lines.is_empty() {
        "nothing changed".into()
    } else {
        lines.join("\n")
    }
}

fn length(value: &Value) -> String {
    match value.as_u64() {
        Some(days) => format!("{days} days"),
        None => "open-ended".into(),
    }
}

fn every(value: &Value) -> String {
    format!("checkpoint every {value}")
}

/// A horizon's clock: "Day N/L · block k", "starts in N days" or "ended".
fn clock(h: &Value) -> String {
    let of = h["length_days"]
        .as_u64()
        .map_or_else(|| "open".into(), |l| l.to_string());
    match h["day"].as_i64() {
        Some(day) => format!("Day {day}/{of} · block {}", h["block"]),
        None if h["starts_in"].is_i64() => format!(
            "starts in {} days ({})",
            h["starts_in"],
            text(&h["start_day"])
        ),
        None => match h["ended_on"].as_str() {
            Some(end) => format!("ended {end}"),
            None => "not running".into(),
        },
    }
}

fn colour(value: &Value, over: bool) -> String {
    match value.as_str() {
        Some(c) if over => format!("{c} (over)"),
        Some(c) => c.to_owned(),
        None => "no colour".into(),
    }
}

/// Each horizon briefly: "Quran 1000 Day 12/1000 · Health starts in 3 days".
fn horizon_days(list: &Value) -> String {
    rows(list)
        .iter()
        .map(|h| match h["day"].as_i64() {
            Some(day) => format!("{} Day {day}", text(&h["name"])),
            None => format!("{} starts in {} days", text(&h["name"]), h["starts_in"]),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The second line of `salah status`: each horizon's Day N, colour, streak,
/// the nearest checkpoint and the number due.
pub fn status_horizon(status: &Value) -> Option<String> {
    let list = rows(&status["horizons"]);
    if list.is_empty() {
        return None;
    }
    let mut line = horizon_days(&status["horizons"]);
    if list.iter().any(|h| h["day"].is_i64()) {
        line.push_str(&format!(
            " · {} · streak {}",
            colour(&status["day_colour"], status["day_over"] == true),
            status["streak"]
        ));
    }
    let next = &status["next_checkpoint"];
    if next.is_object() {
        line.push_str(&format!(
            " · next checkpoint: {} day {} on {} (in {} days)",
            text(&next["horizon_name"]),
            next["checkpoint"],
            text(&next["date"]),
            next["days_left"]
        ));
    }
    if let Some(due) = status["checkpoints_due"].as_u64().filter(|d| *d > 0) {
        line.push_str(&format!(" · {due} due"));
    }
    Some(line)
}

fn horizon_line(h: &Value) -> String {
    let next = &h["next_checkpoint"];
    let next = if next.is_object() {
        format!(
            "  next checkpoint day {} on {} (in {} days)",
            next["checkpoint"],
            text(&next["date"]),
            next["days_left"]
        )
    } else {
        String::new()
    };
    let due = match h["checkpoints_due"].as_u64() {
        Some(n) if n > 0 => format!("  {n} due"),
        _ => String::new(),
    };
    format!(
        "{}  {}  from {}  {}{next}{due}",
        short(&h["id"]),
        text(&h["name"]),
        text(&h["start_day"]),
        clock(h)
    )
}

/// `horizon.list`: one line per horizon.
pub fn horizons(result: &Value) -> String {
    let list = rows(result);
    if list.is_empty() {
        return "no horizons; add one with `salah horizon add NAME --start YYYY-MM-DD`".into();
    }
    list.iter().map(horizon_line).collect::<Vec<_>>().join("\n")
}

/// `horizon.get`: the horizon, its checkpoints, the due ones and its projects.
pub fn horizon(result: &Value) -> String {
    let h = &result["horizon"];
    let mut lines = vec![horizon_line(h)];
    lines.push(format!(
        "  {}  {}-day blocks",
        every(&h["checkpoint_every"]),
        h.get("effective_block_days").unwrap_or(&h["block_days"])
    ));
    if let Some(outcome) = h["outcome"].as_str() {
        lines.push(format!("  outcome: {outcome}"));
    }
    for m in rows(&result["members"]) {
        let state = match m["left_on"].as_str() {
            Some(left) => format!("{} – {left}", text(&m["joined_on"])),
            None => format!("from {}", text(&m["joined_on"])),
        };
        lines.push(format!(
            "  {}  {}  {state}",
            text(&m["project"]["name"]),
            text(&m["kind"]),
        ));
    }
    for c in rows(&result["checkpoints"]) {
        lines.push(checkpoint_line(c));
    }
    for d in rows(&result["due"]) {
        lines.push(format!(
            "  due: checkpoint day {} ({}){}",
            d["checkpoint"],
            text(&d["date"]),
            if d["final"] == true { ", final" } else { "" }
        ));
    }
    lines.join("\n")
}

fn checkpoint_line(c: &Value) -> String {
    let reviewed = match (c["review_id"].as_str(), c["horizon_decision"].as_str()) {
        (Some(_), Some(d)) => format!("reviewed ({d})"),
        (Some(_), None) => "reviewed".into(),
        _ => "—".into(),
    };
    format!(
        "  checkpoint day {} ({}){}{}: {reviewed}",
        c["checkpoint"],
        text(&c["date"]),
        if c["final"] == true { ", final" } else { "" },
        if c["scheduled"] == false {
            ", off schedule"
        } else {
            ""
        },
    )
}

pub fn goals(result: &Value) -> String {
    rows(result)
        .iter()
        .map(goal_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// "Quran + Literature", "All work", with " except A, B" for exclusions.
fn goal_scope(row: &Value) -> String {
    let labels = |list: &Value| {
        rows(list)
            .iter()
            .map(|t| text(&t["label"]).to_owned())
            .collect::<Vec<_>>()
    };
    let include = labels(&row["scope"]["include"]);
    let mut scope = if include.is_empty() {
        row["scope_label"].as_str().unwrap_or("All work").to_owned()
    } else {
        include.join(" + ")
    };
    let exclude = labels(&row["scope"]["exclude"]);
    if !exclude.is_empty() {
        scope.push_str(&format!(" except {}", exclude.join(", ")));
    }
    scope
}

fn goal_line(row: &Value) -> String {
    let scope = goal_scope(row);
    let metric = row["metric_id"].as_str().unwrap_or("minutes");
    let direction = if row["direction"] == "at_most" {
        "at most"
    } else {
        "at least"
    };
    if row["paused"] == true {
        return format!(
            "{}  {}  paused ({})",
            text(&row["id"]),
            scope,
            text(&row["paused_project"]["name"])
        );
    }
    let progress = &row["progress"];
    let value = if progress["error"] == "sum_overflow" {
        "sum overflow".into()
    } else {
        progress["value"]
            .as_f64()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into())
    };
    format!(
        "{}  {}  {}  {} {} {}  ({} so far, {})",
        text(&row["id"]),
        scope,
        text(&row["period"]),
        direction,
        tiers(row),
        metric,
        value,
        text(&progress["state"])
    )
}

/// `floor / target / ceiling`, with `—` for an absent floor or ceiling.
fn tiers(row: &Value) -> String {
    let part = |v: &Value| v.as_f64().map_or_else(|| "—".into(), |v| v.to_string());
    if row["floor"].is_null() && row["ceiling"].is_null() {
        return part(&row["target"]);
    }
    format!(
        "{} / {} / {}",
        part(&row["floor"]),
        part(&row["target"]),
        part(&row["ceiling"])
    )
}

pub fn goal_history(result: &Value) -> String {
    rows(result)
        .iter()
        .map(|p| {
            let value = if p["error"] == "sum_overflow" {
                "sum overflow".into()
            } else {
                p["value"].to_string()
            };
            format!(
                "{} to {}  tiers {}  value {}  {}",
                text(&p["from"]),
                text(&p["to"]),
                tiers(p),
                value,
                text(&p["state"])
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rate(value: &Value) -> String {
    value
        .as_f64()
        .map(|v| format!("{v:.1}/h"))
        .unwrap_or_else(|| "—".into())
}

fn session_line(row: &Value) -> String {
    let title = row["item"]["title"].as_str().unwrap_or("No task");
    let mut line = format!(
        "  {}  {}  {} min  {}",
        text(&row["day"]),
        text(&row["block"]),
        row["minutes"].as_i64().unwrap_or(0),
        title
    );
    if let Some(note) = row["note"].as_str().filter(|n| !n.is_empty()) {
        line.push_str(&format!("  \"{note}\""));
    }
    for entry in rows(&row["notes"]) {
        line.push_str(&format!(
            "\n    {}  {}",
            text(&entry["at"]),
            text(&entry["text"])
        ));
    }
    if row["notes_more"] == true {
        line.push_str(&format!(
            "\n    Showing {} of {} entries",
            rows(&row["notes"]).len(),
            row["notes_count"]
        ));
    }
    line
}

fn minutes_lines(title: &str, groups: &Value, out: &mut Vec<String>) {
    if rows(groups).is_empty() {
        return;
    }
    out.push(format!("{title}:"));
    for g in rows(groups) {
        out.push(format!("  {}  {} min", text(&g["name"]), g["minutes"]));
    }
}

/// The weekly review: summary lines, then the saved reflection.
pub fn review(result: &Value) -> String {
    let s = &result["summary"];
    let mut out = vec![format!("Week of {}", text(&result["week"]))];
    minutes_lines("By project", &s["by_project"], &mut out);
    minutes_lines("By epic", &s["by_epic"], &mut out);
    if !rows(&s["goals_met"]).is_empty() {
        out.push("Goals met:".into());
        out.extend(
            rows(&s["goals_met"])
                .iter()
                .map(|g| format!("  {}", goal_line(g))),
        );
    }
    if !rows(&s["goals"]).is_empty() {
        out.push("Goals:".into());
        for g in rows(&s["goals"]) {
            let c = &g["counts"];
            out.push(format!(
                "  {}  periods: green {} · over {} · yellow {} · red {} · none {} · paused {}",
                goal_line(g),
                c["green"],
                c["over"],
                c["yellow"],
                c["red"],
                c["none"],
                c["paused"]
            ));
        }
    }
    for (key, label) in [
        ("by_project", "project groups"),
        ("by_epic", "epic groups"),
        ("goals_met", "goal periods that reached their target"),
    ] {
        let shown = rows(&s[key]).len() as u64;
        if let Some(total) = s[format!("{key}_count")].as_u64().filter(|&n| n > shown) {
            out.push(format!("Showing {shown} of {total} {label}"));
        }
    }
    out.push(format!(
        "Distractions: {} (previous week {})",
        rate(&s["distractions_per_hour"]),
        rate(&s["previous_distractions_per_hour"])
    ));
    out.push(format!("Open backlog tasks: {}", s["open_backlog_count"]));
    if !rows(&s["sessions_with_notes"]).is_empty() {
        out.push("Sessions with notes:".into());
        out.extend(rows(&s["sessions_with_notes"]).iter().map(session_line));
    }
    if s["sessions_with_notes_more"] == true {
        out.push(format!(
            "Showing {} of {} noted sessions",
            rows(&s["sessions_with_notes"]).len(),
            s["sessions_with_notes_count"]
        ));
    }
    match result["note"].as_str().filter(|n| !n.is_empty()) {
        Some(note) => out.push(format!("Reflection:\n{note}")),
        None => out.push("No reflection saved.".into()),
    }
    out.join("\n")
}

/// Insights: minutes by block, weekday and hour, plus ranked sessions.
pub fn insights(result: &Value) -> String {
    let mut out = vec!["By block:".to_owned()];
    for b in rows(&result["by_block"]) {
        out.push(format!(
            "  {}  {} min  {} sessions  focus {}  distractions {}",
            text(&b["block"]),
            b["minutes"],
            b["sessions"],
            b["focus_avg"]
                .as_f64()
                .map_or("—".into(), |v| format!("{v:.1}")),
            rate(&b["distractions_per_hour"])
        ));
    }
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    out.push("By weekday:".into());
    for w in rows(&result["by_weekday"]) {
        let day = w["weekday"]
            .as_u64()
            .and_then(|d| DAYS.get((d as usize + 6) % 7).copied())
            .unwrap_or("?");
        out.push(format!(
            "  {day}  {} min  {} sessions  distractions {}",
            w["minutes"],
            w["sessions"],
            rate(&w["distractions_per_hour"])
        ));
    }
    out.push("By start hour:".into());
    for h in rows(&result["by_hour"])
        .iter()
        .filter(|h| h["sessions"] != 0)
    {
        out.push(format!(
            "  {:02}:00  {} min  {} sessions",
            h["hour"].as_u64().unwrap_or(0),
            h["minutes"],
            h["sessions"]
        ));
    }
    out.push("Distractions by week:".into());
    for w in rows(&result["distractions_by_week"]) {
        out.push(format!("  {}  {}", text(&w["week"]), rate(&w["per_hour"])));
    }
    out.push("Planned vs actual:".into());
    for r in rows(&result["on_plan"]) {
        let blocks = rows(&r["planned_blocks"]);
        if r["planned_block"].is_null() && blocks.is_empty() {
            out.push(format!("  {}  {} min", text(&r["name"]), r["minutes"]));
            continue;
        }
        let label = if blocks.is_empty() {
            text(&r["planned_block"]).to_owned()
        } else {
            blocks.iter().map(text).collect::<Vec<_>>().join(", ")
        };
        out.push(format!(
            "  {}  {} of {} min on plan ({label})",
            text(&r["name"]),
            r["on_plan_minutes"],
            r["scored_minutes"],
        ));
    }
    for (title, key) in [("Best sessions", "best"), ("Hardest sessions", "hardest")] {
        out.push(format!("{title}:"));
        out.extend(rows(&result[key]).iter().map(session_line));
    }
    out.join("\n")
}

pub fn resources(result: &Value) -> String {
    rows(result)
        .iter()
        .map(resource_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn resource_line(resource: &Value) -> String {
    let kind = text(&resource["kind"]);
    let mut line = format!("{kind} {}", text(&resource["id"]));
    for field in ["title", "body", "url", "remind_at"] {
        if let Some(value) = resource[field].as_str() {
            line.push_str("  ");
            line.push_str(value);
        }
    }
    if resource["done"] == true {
        line.push_str("  (done)");
    }
    line
}

pub fn items(result: &Value) -> String {
    rows(result)
        .iter()
        .map(|item| {
            format!(
                "{}  {:<8} {}  ({}){}",
                short(&item["id"]),
                item["block"].as_str().unwrap_or("backlog"),
                text(&item["title"]),
                text(&item["schedule_text"]),
                if item["paused"] == true {
                    " [paused]"
                } else {
                    ""
                },
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn projects(result: &Value) -> String {
    rows(result)
        .iter()
        .map(|project| {
            let metrics: Vec<&str> = rows(&project["metrics"])
                .iter()
                .map(|metric| text(&metric["metric_id"]))
                .collect();
            format!(
                "{}  {}  {}  [{}]{}",
                short(&project["id"]),
                text(&project["color"]),
                text(&project["name"]),
                metrics.join(", "),
                if project["archived"] == true {
                    " [archived]"
                } else {
                    ""
                },
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Backlog rows in order, with the project and planned minutes.
pub fn backlog(result: &Value) -> String {
    let lines: Vec<String> = rows(result)
        .iter()
        .map(|item| {
            let minutes = match &item["planned_minutes"] {
                Value::Number(n) => format!("  {n} min"),
                _ => String::new(),
            };
            format!(
                "{}  {}{}{minutes}",
                short(&item["id"]),
                text(&item["title"]),
                item["project"]["name"]
                    .as_str()
                    .map(|name| format!("  [{name}]"))
                    .unwrap_or_default(),
            )
        })
        .collect();
    if lines.is_empty() {
        "the backlog is empty".into()
    } else {
        lines.join("\n")
    }
}

/// Epics with their status and recorded work.
pub fn epics(result: &Value) -> String {
    rows(result)
        .iter()
        .map(|epic| {
            format!(
                "{}  {:<8} {}  {} min in {} sessions{}",
                short(&epic["id"]),
                text(&epic["status"]),
                text(&epic["name"]),
                epic["total_minutes"],
                epic["sessions"],
                if epic["paused"] == true {
                    " [paused]"
                } else {
                    ""
                },
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tags and metrics: id and name.
pub fn named_rows(result: &Value) -> String {
    rows(result)
        .iter()
        .map(|row| format!("{}  {}", short(&row["id"]), text(&row["name"])))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The day's blocks with their items, done ones ticked.
pub fn day(plan: &Value) -> String {
    let fulfilment = &plan["fulfilment"];
    let mut lines = vec![format!(
        "{}  {}/{} done · {}/{} min",
        text(&plan["day"]),
        fulfilment["done_items"],
        fulfilment["planned_items"],
        fulfilment["actual_minutes"],
        fulfilment["planned_minutes"],
    )];
    let h = &plan["horizon"];
    if rows(&h["horizons"]).iter().any(|h| h["day"].is_i64()) {
        lines.push(day_line(h));
    }
    for block in rows(&plan["blocks"]) {
        lines.push(format!(
            "{}–{}  {} / {} min",
            text(&block["start"]),
            text(&block["end"]),
            block["actual_minutes"],
            block["capacity_minutes"],
        ));
        for item in rows(&block["items"]) {
            let mark = if item["done"].as_bool() == Some(true) {
                "x"
            } else {
                " "
            };
            lines.push(format!(
                "  [{mark}] {}  {}  {}",
                text(&item["title"]),
                text(&item["detail_text"]),
                short(&item["id"]),
            ));
        }
    }
    lines.join("\n")
}

pub fn stats(stats: &Value) -> String {
    let totals = &stats["totals"];
    let mut lines = vec![format!(
        "{} to {}: {} min in {} sessions on {} days",
        text(&stats["range"]["from"]),
        text(&stats["range"]["to"]),
        totals["minutes"],
        totals["sessions"],
        totals["active_days"],
    )];
    for project in rows(&stats["projects"]) {
        lines.push(format!(
            "  {}  {} min",
            text(&project["name"]),
            project["minutes"],
        ));
    }
    lines.join("\n")
}

fn day_line(h: &Value) -> String {
    format!(
        "{} · {} · streak {}",
        horizon_days(&h["horizons"]),
        colour(&h["colour"], h["over"] == true),
        h["streak"]
    )
}

fn attached(p: &Value) -> String {
    rows(&p["horizons"])
        .iter()
        .map(|a| format!("{} {}", text(&a["horizon_name"]), text(&a["kind"])))
        .collect::<Vec<_>>()
        .join(", ")
}

fn plan_line(kind: &str, row: &Value) -> String {
    let planned = row["planned_minutes"]
        .as_i64()
        .map_or_else(|| "—".into(), |m| m.to_string());
    let mark = if row["done"] == true { "x" } else { " " };
    format!(
        "    [{mark}] {kind} {}  {} / {planned} min",
        text(&row["title"]),
        row["minutes"]
    )
}

/// `report.day`: Day N and colour, then each horizon project's goals and plan.
pub fn report_day(result: &Value) -> String {
    let mut out = vec![text(&result["day"]).to_owned()];
    let h = &result["horizon"];
    if result["available"] == true {
        out.push(day_line(h));
    } else if h.is_null() {
        out.push("no horizons; add one with `salah horizon add NAME --start YYYY-MM-DD`".into());
    } else {
        out.push("no horizon runs that day".into());
    }
    for p in rows(&result["projects"]) {
        out.push(format!(
            "{}  ({})  {} min · planned {} min · {}",
            text(&p["project"]["name"]),
            attached(p),
            p["minutes"],
            p["planned_minutes"],
            colour(&p["colour"], p["over"] == true)
        ));
        out.extend(
            rows(&p["goals"])
                .iter()
                .map(|g| format!("    {}", goal_line(g))),
        );
        out.extend(rows(&p["routines"]).iter().map(|r| plan_line("routine", r)));
        out.extend(rows(&p["tasks"]).iter().map(|r| plan_line("task", r)));
    }
    let all = &result["all_work"];
    out.push(format!("All work  {} min", all["minutes"]));
    out.extend(
        rows(&all["goals"])
            .iter()
            .map(|g| format!("    {}", goal_line(g))),
    );
    out.join("\n")
}

fn colour_counts(c: &Value) -> String {
    format!(
        "green {} (over {}) · yellow {} · red {} · none {}",
        c["green"], c["over"], c["yellow"], c["red"], c["none"]
    )
}

/// `report.week`: day colours, then each horizon project's week.
pub fn report_week(result: &Value) -> String {
    let mut out = vec![format!(
        "Week {} – {}{}",
        text(&result["week"]),
        text(&result["to"]),
        if result["available"] == true {
            ""
        } else {
            "  (the week report appears after the horizon's first week)"
        }
    )];
    out.push(format!("Days: {}", colour_counts(&result["colours"])));
    for p in rows(&result["projects"]) {
        out.push(format!(
            "{}  ({})  {} / {} min planned · distractions {}",
            text(&p["project"]["name"]),
            attached(p),
            p["minutes"],
            p["planned_minutes"],
            rate(&p["distractions_per_hour"])
        ));
        out.push(format!("    days: {}", colour_counts(&p["colours"])));
        out.extend(
            rows(&p["goals"])
                .iter()
                .map(|g| format!("    {}", goal_line(g))),
        );
    }
    let all = &result["all_work"];
    out.push(format!("All work  {} min", all["minutes"]));
    out.extend(
        rows(&all["goals"])
            .iter()
            .map(|g| format!("    {}", goal_line(g))),
    );
    out.join("\n")
}

fn decision_line(d: &Value) -> String {
    let note = d["note"]
        .as_str()
        .map(|n| format!("  {n}"))
        .unwrap_or_default();
    format!(
        "  {}: {}{note}",
        text(&d["project"]["name"]),
        text(&d["decision"]),
    )
}

fn review_head(r: &Value) -> String {
    let decision = r["horizon_decision"]
        .as_str()
        .map(|d| match r["renew_length_days"].as_u64() {
            Some(l) if d == "renew" => format!("  renew ({l} days)"),
            None if d == "renew" => "  renew (open-ended)".into(),
            _ => format!("  {d}"),
        })
        .unwrap_or_default();
    format!(
        "checkpoint review {}  {}  checkpoint day {} ({}){}  held {}{decision}",
        short(&r["id"]),
        text(&r["horizon_name"]),
        r["checkpoint"],
        text(&r["date"]),
        if r["final"] == true { ", final" } else { "" },
        text(&r["day"]),
    )
}

fn percent(value: &Value) -> String {
    value
        .as_f64()
        .map(|v| format!("{v}%"))
        .unwrap_or_else(|| "—".into())
}

fn adherence(a: &Value) -> String {
    format!(
        "green {} · yellow {} · red {} of {} scored days (none {})",
        percent(&a["green_percent"]),
        percent(&a["yellow_percent"]),
        percent(&a["red_percent"]),
        a["scored"],
        a["none"]
    )
}

fn test_lines(tests: &Value, indent: &str) -> Vec<String> {
    rows(tests)
        .iter()
        .map(|t| {
            let values = rows(&t["values"])
                .iter()
                .map(|v| format!("{} {}", text(&v["name"]), v["value"]))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{indent}test {}  {}  {}",
                text(&t["day"]),
                text(&t["title"]),
                if values.is_empty() {
                    "no values"
                } else {
                    &values
                }
            )
        })
        .collect()
}

/// `report.month`: day colours, then each horizon project's month and trend.
pub fn report_month(result: &Value) -> String {
    let mut out = vec![format!(
        "Month {}{}",
        text(&result["month"]),
        if result["available"] == true {
            ""
        } else {
            "  (the month report appears after the horizon's first month)"
        }
    )];
    out.push(format!("Days: {}", colour_counts(&result["colours"])));
    for p in rows(&result["projects"]) {
        out.push(format!(
            "{}  ({})  {} min ({:+} vs {} last month) · distractions {}",
            text(&p["project"]["name"]),
            attached(p),
            p["minutes"],
            p["change_minutes"].as_i64().unwrap_or(0),
            p["previous_minutes"],
            rate(&p["distractions_per_hour"])
        ));
        out.push(format!("    days: {}", colour_counts(&p["colours"])));
        out.extend(
            rows(&p["goals"])
                .iter()
                .map(|g| format!("    {}", goal_line(g))),
        );
    }
    let all = &result["all_work"];
    out.push(format!(
        "All work  {} min ({:+} vs {} last month)",
        all["minutes"],
        all["change_minutes"].as_i64().unwrap_or(0),
        all["previous_minutes"]
    ));
    out.extend(
        rows(&all["goals"])
            .iter()
            .map(|g| format!("    {}", goal_line(g))),
    );
    out.join("\n")
}

/// `report.block`: adherence, hours and outcome tests per horizon project.
pub fn report_block(result: &Value) -> String {
    let mut out = vec![format!(
        "{}  Block {}  {} – {}{}",
        text(&result["horizon"]["name"]),
        result["block"],
        text(&result["from"]),
        text(&result["to"]),
        if result["available"] == true {
            ""
        } else {
            "  (the block report appears after the first block)"
        }
    )];
    out.push(format!("Days: {}", adherence(&result["adherence"])));
    for p in rows(&result["projects"]) {
        out.push(format!(
            "{}  ({})  {} h",
            text(&p["project"]["name"]),
            text(&p["kind"]),
            p["hours"]
        ));
        out.push(format!("    days: {}", adherence(&p["adherence"])));
        out.extend(test_lines(&p["tests"], "    "));
    }
    out.push(format!("All work  {} min", result["all_work_minutes"]));
    out.join("\n")
}

/// `report.horizon`: the horizon with its checkpoints, adherence per block
/// and every project's span, adherence and tests.
pub fn report_horizon(result: &Value) -> String {
    let h = &result["horizon"];
    let mut out = vec![horizon_line(h)];
    if let Some(outcome) = h["outcome"].as_str() {
        out.push(format!("  outcome: {outcome}"));
    }
    for c in rows(&result["checkpoints"]) {
        out.push(checkpoint_line(c));
    }
    for b in rows(&result["adherence"]) {
        out.push(format!("  block {}: {}", b["block"], adherence(b)));
    }
    for p in rows(&result["projects"]) {
        let left = p["left_on"]
            .as_str()
            .map(|l| format!("  left after {l}"))
            .unwrap_or_default();
        out.push(format!(
            "{}  {}  from {}{left}",
            text(&p["project"]["name"]),
            text(&p["kind"]),
            text(&p["joined_on"])
        ));
        for b in rows(&p["adherence"]) {
            out.push(format!("  block {}: {}", b["block"], adherence(b)));
        }
        out.extend(test_lines(&p["tests"], "  "));
    }
    out.join("\n")
}

/// `checkpoint.pending`: each horizon due for review with its window.
pub fn checkpoint_pending(result: &Value) -> String {
    if result["available"] != true {
        return "No checkpoint is due for review.".into();
    }
    let mut out = Vec::new();
    for h in rows(&result["horizons"]) {
        let horizon_decisions = rows(&h["horizon_decisions"])
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join("/");
        out.push(format!(
            "{}  checkpoint day {} ({}){}{}",
            text(&h["horizon"]["name"]),
            h["checkpoint"],
            text(&h["date"]),
            if h["final"] == true { ", final" } else { "" },
            if horizon_decisions.is_empty() {
                String::new()
            } else {
                format!("  horizon: {horizon_decisions}")
            }
        ));
        if let Some(outcome) = h["horizon"]["outcome"].as_str() {
            out.push(format!("  outcome: {outcome}"));
        }
        if let Some(focus) = h["focus"]["name"].as_str() {
            out.push(format!("  focus: {focus}"));
        }
        out.push(format!(
            "  since {}: {}",
            text(&h["since"]),
            adherence(&h["adherence"])
        ));
        for p in rows(&h["projects"]) {
            out.push(format!(
                "  {}  ({})  {} min · {}",
                text(&p["project"]["name"]),
                text(&p["kind"]),
                p["minutes"],
                adherence(&p["adherence"])
            ));
            out.extend(test_lines(&p["tests"], "    "));
            if !rows(&p["previous_tests"]).is_empty() {
                out.push("    previous window:".into());
                out.extend(test_lines(&p["previous_tests"], "      "));
            }
        }
    }
    out.join("\n")
}

/// `checkpoint.reviews`: saved reviews, newest first.
pub fn checkpoint_reviews(result: &Value) -> String {
    let list = rows(result);
    if list.is_empty() {
        return "no checkpoint reviews yet".into();
    }
    let mut out = Vec::new();
    for r in list {
        out.push(review_head(r));
        out.extend(rows(&r["decisions"]).iter().map(decision_line));
        if let Some(name) = r["focus_project"]["name"].as_str() {
            out.push(format!("  focus: {name}"));
        }
        if let Some(note) = r["note"].as_str() {
            out.push(format!("  note: {note}"));
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_reports_show_the_timestamp_and_text_of_note_entries() {
        let review_fixture: Value =
            serde_json::from_str(include_str!("../tests/fixtures/rpc/review_get.json")).unwrap();
        let text = review(&review_fixture["result"]);
        assert!(text.contains("2031-05-14T04:30:00Z  At the shop"));
        assert!(text.contains("Monday"));
        let insights_fixture: Value =
            serde_json::from_str(include_str!("../tests/fixtures/rpc/insights.json")).unwrap();
        let text = insights(&insights_fixture["result"]);
        assert!(text.contains("2031-05-14T06:49:00Z  Paragraph 2"));
        assert!(text.contains("Chapter 1"));
    }
}
