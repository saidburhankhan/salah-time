//! Report subcommands: `salah stats table` and `salah sessions list`. Each
//! builds the params of one protocol method and prints its JSON result.

use crate::local::Local;
use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

/// The range and filter every report shares. `none` selects unassigned work.
#[derive(Args)]
pub struct ReportScope {
    #[arg(long, value_name = "YYYY-MM-DD", requires = "to")]
    from: Option<String>,
    #[arg(long, value_name = "YYYY-MM-DD", requires = "from")]
    to: Option<String>,
    /// Days ending today (default 30)
    #[arg(long, conflicts_with_all = ["from", "to"])]
    days: Option<i64>,
    /// Project id, or `none` for work without a project
    #[arg(long, value_name = "ID")]
    project: Option<String>,
    /// Tag id, or `none` for work without a tag
    #[arg(long, value_name = "ID")]
    tag: Option<String>,
    /// Epic id, or `none` for work outside any epic
    #[arg(long, value_name = "ID")]
    epic: Option<String>,
    /// Item id or unique prefix, or `none` for work without a task
    #[arg(long, value_name = "ID")]
    item: Option<String>,
}

/// Duration and metric bounds that narrow which sessions a report covers.
#[derive(Args)]
pub struct MeasureArgs {
    #[arg(long, value_name = "MINUTES")]
    min_minutes: Option<i64>,
    #[arg(long, value_name = "MINUTES")]
    max_minutes: Option<i64>,
    #[arg(long, value_name = "N")]
    min_focus: Option<f64>,
    #[arg(long, value_name = "N")]
    max_focus: Option<f64>,
    #[arg(long, value_name = "N")]
    min_quality: Option<f64>,
    #[arg(long, value_name = "N")]
    max_quality: Option<f64>,
    /// Require a recorded value for a metric, repeatable
    #[arg(long = "has-value", value_name = "METRIC")]
    has_value: Vec<String>,
    /// Lower bound of any metric, including distractions_per_hour, repeatable
    #[arg(long = "min", value_name = "METRIC=VALUE")]
    min: Vec<String>,
    /// Upper bound of any metric, repeatable
    #[arg(long = "max", value_name = "METRIC=VALUE")]
    max: Vec<String>,
}

#[derive(Subcommand)]
pub enum StatsCommand {
    /// The general table: one row per week, day, block, project, epic, tag or task
    Table(StatsTableArgs),
    /// Trend lines: one point per day or week, one series per measure and split key
    Series(StatsSeriesArgs),
}

#[derive(Args)]
pub struct StatsSeriesArgs {
    #[command(flatten)]
    scope: ReportScope,
    /// day (default) or week
    #[arg(long)]
    interval: Option<String>,
    /// block, project, epic, tag or item: one series per key (top 8 plus Other)
    #[arg(long)]
    split: Option<String>,
    /// minutes, sessions, a metric id or distractions_per_hour, repeatable
    #[arg(long = "measure", value_name = "ID", required = true)]
    measure: Vec<String>,
    #[command(flatten)]
    measures: MeasureArgs,
}

#[derive(Args)]
pub struct StatsTableArgs {
    #[command(flatten)]
    scope: ReportScope,
    /// week (default), day, block, project, epic, tag or item
    #[arg(long)]
    group: Option<String>,
    #[command(flatten)]
    measures: MeasureArgs,
}

#[derive(Subcommand)]
pub enum SessionsCommand {
    /// Finished sessions newest first, with notes (the Notes page)
    List(SessionsListArgs),
}

#[derive(Args)]
pub struct SessionsListArgs {
    #[command(flatten)]
    scope: ReportScope,
    /// Include sessions without a note
    #[arg(long)]
    all: bool,
    /// Case-insensitive text in the note or any timestamped entry
    #[arg(long)]
    q: Option<String>,
    #[command(flatten)]
    measures: MeasureArgs,
    /// Rows per page (default 100, at most 500)
    #[arg(long)]
    limit: Option<i64>,
    /// The `next` cursor of the previous page
    #[arg(long)]
    before: Option<String>,
}

fn scope(local: &Local<'_>, scope: ReportScope) -> Result<Map<String, Value>, String> {
    let mut params = Map::new();
    let item = scope.item.map(|id| local.report_item_id(&id)).transpose()?;
    for (key, value) in [
        ("from", scope.from.map(Value::from)),
        ("to", scope.to.map(Value::from)),
        ("days", scope.days.map(Value::from)),
        ("project_id", scope.project.map(Value::from)),
        ("tag_id", scope.tag.map(Value::from)),
        ("epic_id", scope.epic.map(Value::from)),
        ("item_id", item.map(Value::from)),
    ] {
        if let Some(value) = value {
            params.insert(key.into(), value);
        }
    }
    Ok(params)
}

/// Adds `minutes_min`, `minutes_max` and `values` for the bounds given.
pub fn measures(params: &mut Map<String, Value>, args: &MeasureArgs) -> Result<(), String> {
    for (key, value) in [
        ("minutes_min", args.min_minutes),
        ("minutes_max", args.max_minutes),
    ] {
        if let Some(value) = value {
            params.insert(key.into(), value.into());
        }
    }
    let mut bounds = Map::new();
    for metric in &args.has_value {
        bounds.insert(metric.trim().into(), json!({}));
    }
    let mut bound = |metric: &str, side: &str, value: f64| -> Result<(), String> {
        if !value.is_finite() {
            return Err(format!("{metric} bounds must be finite"));
        }
        let entry = bounds.entry(metric).or_insert_with(|| json!({}));
        entry[side] = json!(value);
        Ok(())
    };
    for (metric, side, value) in [
        ("focus", "min", args.min_focus),
        ("focus", "max", args.max_focus),
        ("quality", "min", args.min_quality),
        ("quality", "max", args.max_quality),
    ] {
        if let Some(value) = value {
            bound(metric, side, value)?;
        }
    }
    for (side, pairs) in [("min", &args.min), ("max", &args.max)] {
        for pair in pairs {
            let (metric, value) = pair
                .split_once('=')
                .ok_or_else(|| format!("{pair:?} is not METRIC=VALUE"))?;
            let value: f64 = value
                .trim()
                .parse()
                .map_err(|_| format!("{value:?} is not a number"))?;
            bound(metric.trim(), side, value)?;
        }
    }
    if !bounds.is_empty() {
        params.insert("values".into(), Value::Object(bounds));
    }
    Ok(())
}

fn print(result: &Value) -> Result<(), String> {
    println!(
        "{}",
        serde_json::to_string_pretty(result).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn stats(local: &mut Local<'_>, command: StatsCommand) -> Result<(), String> {
    let args = match command {
        StatsCommand::Table(args) => args,
        StatsCommand::Series(args) => {
            let mut params = scope(local, args.scope)?;
            for (key, value) in [("interval", args.interval), ("split", args.split)] {
                if let Some(value) = value {
                    params.insert(key.into(), value.into());
                }
            }
            params.insert("measures".into(), args.measure.into());
            measures(&mut params, &args.measures)?;
            return print(&local.call("stats.series", Value::Object(params))?);
        }
    };
    let mut params = scope(local, args.scope)?;
    if let Some(group) = args.group {
        params.insert("group".into(), group.into());
    }
    measures(&mut params, &args.measures)?;
    print(&local.call("stats.table", Value::Object(params))?)
}

pub fn sessions(local: &mut Local<'_>, command: SessionsCommand) -> Result<(), String> {
    let SessionsCommand::List(args) = command;
    let mut params = scope(local, args.scope)?;
    params.insert("with_note".into(), json!(!args.all));
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            params.insert(key.into(), value);
        }
    };
    put("q", args.q.map(Value::from));
    put("limit", args.limit.map(Value::from));
    put("before", args.before.map(Value::from));
    measures(&mut params, &args.measures)?;
    print(&local.call("sessions.list", Value::Object(params))?)
}

#[derive(Args)]
pub struct InsightsArgs {
    #[command(flatten)]
    scope: ReportScope,
    #[command(flatten)]
    measures: MeasureArgs,
    #[command(flatten)]
    output: crate::tracking::Output,
}

pub fn insights(local: &mut Local<'_>, args: InsightsArgs) -> Result<(), String> {
    let mut params = scope(local, args.scope)?;
    measures(&mut params, &args.measures)?;
    let result = local.call("insights.get", Value::Object(params))?;
    crate::tracking::print(&args.output, &result, crate::render::insights)
}

#[derive(Subcommand)]
pub enum RoutinesCommand {
    /// List minutes and completion ticks by routine and tracking day
    Activity {
        #[arg(long, value_name = "YYYY-MM-DD")]
        from: String,
        #[arg(long, value_name = "YYYY-MM-DD")]
        to: String,
        #[arg(long, value_name = "ROWS")]
        limit: Option<i64>,
        /// The next cursor returned by the previous page
        #[arg(long, value_name = "CURSOR")]
        before: Option<String>,
        #[command(flatten)]
        output: crate::tracking::Output,
    },
}

pub fn routines(local: &mut Local<'_>, command: RoutinesCommand) -> Result<(), String> {
    let RoutinesCommand::Activity {
        from,
        to,
        limit,
        before,
        output,
    } = command;
    let result = local.call(
        "routines.activity",
        json!({"from":from,"to":to,"limit":limit,"before":before}),
    )?;
    crate::tracking::print(&output, &result, crate::render::pretty)
}

#[derive(Subcommand)]
pub enum NotesCommand {
    /// List the main and timed notes on finished sessions
    List(NotesListArgs),
}

#[derive(Args)]
pub struct NotesListArgs {
    #[command(flatten)]
    scope: ReportScope,
    #[command(flatten)]
    measures: MeasureArgs,
    /// Case-insensitive text in the individual note
    #[arg(long)]
    q: Option<String>,
    /// all, main or entry
    #[arg(long)]
    kind: Option<String>,
    /// Rows per page (default 50, at most 100)
    #[arg(long)]
    limit: Option<i64>,
    /// The next cursor returned by the previous page
    #[arg(long)]
    before: Option<String>,
    #[command(flatten)]
    output: crate::tracking::Output,
}

pub fn notes(local: &mut Local<'_>, command: NotesCommand) -> Result<(), String> {
    let NotesCommand::List(args) = command;
    let mut params = scope(local, args.scope)?;
    for (name, value) in [
        ("q", args.q.map(Value::from)),
        ("kind", args.kind.map(Value::from)),
        ("limit", args.limit.map(Value::from)),
        ("before", args.before.map(Value::from)),
    ] {
        if let Some(value) = value {
            params.insert(name.into(), value);
        }
    }
    measures(&mut params, &args.measures)?;
    let result = local.call("notes.list", Value::Object(params))?;
    crate::tracking::print(&args.output, &result, crate::render::pretty)
}

#[derive(Subcommand)]
pub enum ReportCommand {
    /// Each horizon's day: its day goals against floor / standard / ceiling
    Day(ReportDayArgs),
    /// Every horizon's card: today's colour, this week's colours and the streak
    Horizons {
        /// Also list ended horizons
        #[arg(long)]
        ended: bool,
        #[command(flatten)]
        output: crate::tracking::Output,
    },
    /// One horizon's Monday-to-Sunday week
    Week(SeriesArgs),
    /// One horizon's calendar month
    Month(SeriesArgs),
    /// One block of a horizon
    Block(SeriesArgs),
    /// One horizon from Day 1 through today or its end
    All(SeriesArgs),
    /// One horizon over any --from / --to (default its last 30 days)
    Custom(SeriesArgs),
}

#[derive(Args)]
pub struct ReportDayArgs {
    /// The day (default today)
    #[arg(value_name = "YYYY-MM-DD")]
    date: Option<String>,
    #[command(flatten)]
    output: crate::tracking::Output,
}

/// The params of `report.series` with a `range`: the server resolves the days.
#[derive(Args)]
pub struct SeriesArgs {
    /// Horizon id, unique id prefix or exact name (default the only running one)
    #[arg(long, value_name = "HORIZON")]
    horizon: Option<String>,
    /// Any day of the range (default the horizon's last day so far)
    #[arg(long, value_name = "YYYY-MM-DD", conflicts_with_all = ["from", "to"])]
    anchor: Option<String>,
    /// First day of a custom range
    #[arg(long, value_name = "YYYY-MM-DD", requires = "to")]
    from: Option<String>,
    /// Last day of a custom range
    #[arg(long, value_name = "YYYY-MM-DD", requires = "from")]
    to: Option<String>,
    /// hour, day, week or month: one the range allows
    #[arg(long, value_name = "SIZE")]
    by: Option<String>,
    #[command(flatten)]
    output: crate::tracking::Output,
}

/// The horizon named, or the only one running today.
fn series_horizon(local: &mut Local<'_>, text: Option<&str>) -> Result<String, String> {
    if let Some(text) = text {
        return crate::horizon::horizon_id(local, text);
    }
    let list = local.call("horizon.list", json!({}))?;
    let list = list.as_array().cloned().unwrap_or_default();
    let running: Vec<_> = list.iter().filter(|h| !h["day"].is_null()).collect();
    if let [h] = running.as_slice() {
        return Ok(h["id"].as_str().unwrap_or_default().to_owned());
    }
    let names = |rows: &[&Value]| {
        rows.iter()
            .map(|h| h["name"].as_str().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(if running.is_empty() {
        let all: Vec<_> = list.iter().collect();
        if all.is_empty() {
            "no horizons; add one with `salah horizon add NAME --start YYYY-MM-DD`".into()
        } else {
            format!("no horizon runs today; pass --horizon ({})", names(&all))
        }
    } else {
        format!(
            "more than one horizon runs; pass --horizon ({})",
            names(&running)
        )
    })
}

fn series(local: &mut Local<'_>, range: &str, a: SeriesArgs) -> Result<(), String> {
    let horizon = series_horizon(local, a.horizon.as_deref())?;
    let mut params = Map::new();
    params.insert("horizon_id".into(), horizon.into());
    params.insert("range".into(), range.into());
    for (key, value) in [
        ("anchor", a.anchor),
        ("from", a.from),
        ("to", a.to),
        ("show_by", a.by),
    ] {
        if let Some(value) = value {
            params.insert(key.into(), value.into());
        }
    }
    let result = local.call("report.series", Value::Object(params))?;
    crate::tracking::print(&a.output, &result, crate::render::report_series)
}

pub fn report(local: &mut Local<'_>, command: ReportCommand) -> Result<(), String> {
    match command {
        ReportCommand::Day(a) => {
            let mut params = Map::new();
            if let Some(date) = a.date {
                params.insert("day".into(), json!(date));
            }
            let result = local.call("report.day", Value::Object(params))?;
            crate::tracking::print(&a.output, &result, crate::render::report_day)
        }
        ReportCommand::Horizons { ended, output } => {
            let result = local.call("report.horizons", json!({"include_ended": ended}))?;
            crate::tracking::print(&output, &result, crate::render::report_horizons)
        }
        ReportCommand::Week(a) => series(local, "week", a),
        ReportCommand::Month(a) => series(local, "month", a),
        ReportCommand::Block(a) => series(local, "block", a),
        ReportCommand::All(a) => series(local, "all", a),
        ReportCommand::Custom(a) => series(local, "custom", a),
    }
}
