//! Horizon and checkpoint review commands, through the same protocol
//! methods as every client. A horizon contains its goals (`salah goal add
//! --horizon`) and keeps its own project list (`salah horizon project`).
use crate::{
    local::Local,
    render,
    tracking::{Output, Params, print},
};
use clap::{Args, Subcommand};
use serde_json::{Value, json};

#[derive(Args)]
pub struct HorizonArgs {
    #[command(subcommand)]
    command: Option<HorizonCommand>,
    #[command(flatten)]
    output: Output,
}

#[derive(Subcommand)]
pub enum HorizonCommand {
    /// List horizons (Day N, next checkpoint, checkpoints due)
    List(ListArgs),
    /// Show one horizon: checkpoints, due ones, its goals and their projects
    Show(ShowArgs),
    /// Create a horizon
    Add(AddArgs),
    /// Edit any field of a horizon (checkpoints are recomputed)
    Edit(EditArgs),
    /// End a horizon (default: yesterday is its last day)
    End(EndArgs),
    /// Delete a horizon with its goals and checkpoint reviews (sessions,
    /// projects and tasks stay)
    #[command(alias = "delete")]
    Remove(RemoveArgs),
    /// Add a project to a horizon or remove one from it
    #[command(subcommand)]
    Project(ProjectCommand),
}

#[derive(Subcommand)]
pub enum ProjectCommand {
    /// Put a project on the horizon's list
    Add(ProjectArgs),
    /// Take a project off the horizon and out of its goals' Counts (without
    /// --yes: show what it would change)
    #[command(alias = "delete")]
    Remove {
        #[command(flatten)]
        args: ProjectArgs,
        /// Remove it: without this only the preview is printed
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Args)]
pub struct ProjectArgs {
    /// Horizon id, unique id prefix or exact name
    horizon: String,
    /// Project id, unique id prefix or exact name
    project: String,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct ListArgs {
    /// Also list ended horizons
    #[arg(long)]
    all: bool,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct ShowArgs {
    /// Horizon id, unique id prefix or exact name
    horizon: String,
    /// Also list ended goals
    #[arg(long)]
    all: bool,
    #[command(flatten)]
    output: Output,
}

/// The horizon's length: a number of days or open-ended.
#[derive(Args)]
pub struct LengthArgs {
    /// Length in days (1-36500)
    #[arg(long, value_name = "DAYS", conflicts_with = "open")]
    length: Option<u32>,
    /// Open-ended: checkpoints every interval, no final one
    #[arg(long)]
    open: bool,
}

#[derive(Args)]
pub struct AddArgs {
    /// The horizon's name
    name: String,
    /// Day 1
    #[arg(long, value_name = "YYYY-MM-DD")]
    start: String,
    #[command(flatten)]
    length: LengthArgs,
    /// Days between checkpoints (7-36500, default 100)
    #[arg(long, value_name = "DAYS")]
    every: Option<u32>,
    /// Days per block (7-365, default 100)
    #[arg(long, value_name = "N")]
    block_days: Option<u32>,
    /// What the horizon should achieve, tested at checkpoints
    #[arg(long)]
    outcome: Option<String>,
    #[arg(long)]
    position: Option<i64>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct EditArgs {
    /// Horizon id, unique id prefix or exact name
    horizon: String,
    #[arg(long)]
    name: Option<String>,
    #[arg(long, value_name = "YYYY-MM-DD")]
    start: Option<String>,
    #[command(flatten)]
    length: LengthArgs,
    #[arg(long, value_name = "DAYS")]
    every: Option<u32>,
    #[arg(long, value_name = "N")]
    block_days: Option<u32>,
    #[arg(long, conflicts_with = "clear_outcome")]
    outcome: Option<String>,
    #[arg(long)]
    clear_outcome: bool,
    #[arg(long)]
    position: Option<i64>,
    /// End the horizon on this day (ends its goals)
    #[arg(long, value_name = "YYYY-MM-DD", conflicts_with = "reopen")]
    ended_on: Option<String>,
    /// Run an ended horizon again
    #[arg(long)]
    reopen: bool,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct EndArgs {
    /// Horizon id, unique id prefix or exact name
    horizon: String,
    /// Its last day (default yesterday)
    #[arg(long, value_name = "YYYY-MM-DD")]
    on: Option<String>,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct RemoveArgs {
    /// Horizon id, unique id prefix or exact name
    horizon: String,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

fn length(params: Params, length: LengthArgs) -> Params {
    if length.open {
        params.set("length_days", Value::Null)
    } else {
        params.opt("length_days", length.length)
    }
}

pub fn horizon(local: &mut Local<'_>, args: HorizonArgs) -> Result<(), String> {
    match args.command {
        None => {
            let result = local.call("horizon.list", json!({}))?;
            print(&args.output, &result, render::horizons)
        }
        Some(HorizonCommand::List(a)) => {
            let result = local.call("horizon.list", json!({"include_ended": a.all}))?;
            print(&a.output, &result, render::horizons)
        }
        Some(HorizonCommand::Show(a)) => {
            let id = horizon_id(local, &a.horizon)?;
            let result = local.call("horizon.get", json!({"id": id, "include_ended": a.all}))?;
            print(&a.output, &result, render::horizon)
        }
        Some(HorizonCommand::Add(a)) => {
            let params = length(
                Params::default()
                    .set("name", a.name)
                    .set("start_day", a.start),
                a.length,
            )
            .opt("checkpoint_every", a.every)
            .opt("block_days", a.block_days)
            .opt("outcome", a.outcome)
            .opt("position", a.position);
            let result = local.mutate("horizon.add", params.done())?;
            print(&a.output, &result, render::mutation)
        }
        Some(HorizonCommand::Edit(a)) => {
            let id = horizon_id(local, &a.horizon)?;
            let mut params = length(
                Params::default()
                    .set("id", id)
                    .opt("name", a.name)
                    .opt("start_day", a.start),
                a.length,
            )
            .opt("checkpoint_every", a.every)
            .opt("block_days", a.block_days)
            .opt("outcome", a.outcome)
            .opt("position", a.position)
            .opt("ended_on", a.ended_on)
            .opt("expected_version", a.expected_version);
            if a.clear_outcome {
                params = params.set("outcome", Value::Null);
            }
            if a.reopen {
                params = params.set("ended_on", Value::Null);
            }
            let result = local.mutate("horizon.edit", params.done())?;
            print(&a.output, &result, render::mutation)
        }
        Some(HorizonCommand::End(a)) => {
            let id = horizon_id(local, &a.horizon)?;
            let params = Params::default()
                .set("id", id)
                .opt("ended_on", a.on)
                .opt("expected_version", a.expected_version);
            let result = local.mutate("horizon.end", params.done())?;
            print(&a.output, &result, render::mutation)
        }
        Some(HorizonCommand::Remove(a)) => {
            let id = horizon_id(local, &a.horizon)?;
            let params = Params::default()
                .set("id", id)
                .opt("expected_version", a.expected_version);
            let result = local.mutate("horizon.remove", params.done())?;
            print(&a.output, &result, render::mutation)
        }
        Some(HorizonCommand::Project(ProjectCommand::Add(a))) => {
            let params = json!({
                "horizon_id": horizon_id(local, &a.horizon)?,
                "project_id": project_id(local, &a.project)?,
            });
            let result = local.mutate("horizon.project_add", params)?;
            print(&a.output, &result, render::mutation)
        }
        Some(HorizonCommand::Project(ProjectCommand::Remove { args: a, yes })) => {
            let params = json!({
                "horizon_id": horizon_id(local, &a.horizon)?,
                "project_id": project_id(local, &a.project)?,
            });
            if yes {
                let result = local.mutate("horizon.project_remove", params)?;
                print(&a.output, &result, render::mutation)
            } else {
                let mut params = params;
                params["preview"] = json!(true);
                let result = local.call("horizon.project_remove", params)?;
                print(&a.output, &result, render::project_removal)
            }
        }
    }
}

/// An id among `rows`: exact id, unique id prefix of at least four
/// characters, or exact (case-insensitive) name.
pub(crate) fn resolve(rows: &[Value], text: &str, what: &str) -> Result<String, String> {
    let id = |p: &Value| p["id"].as_str().unwrap_or_default().to_owned();
    if let Some(p) = rows.iter().find(|p| p["id"] == text) {
        return Ok(id(p));
    }
    let named: Vec<_> = rows
        .iter()
        .filter(|p| {
            p["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(text))
        })
        .collect();
    let prefixed: Vec<_> = rows
        .iter()
        .filter(|p| text.len() >= 4 && id(p).starts_with(text))
        .collect();
    // A renewed horizon shares its name with its ended predecessor: the
    // running one wins.
    let running: Vec<_> = named
        .iter()
        .copied()
        .filter(|p| p.get("ended_on").is_some_and(Value::is_null))
        .collect();
    let named = if named.len() > 1 && running.len() == 1 {
        running
    } else {
        named
    };
    match (named.as_slice(), prefixed.as_slice()) {
        ([p], _) | ([], [p]) => Ok(id(p)),
        ([], []) => Err(format!("no {what} {text:?}")),
        _ => Err(format!("{text:?} names more than one {what}; use its id")),
    }
}

/// A project id, a unique id prefix of at least four characters, or an
/// exact (case-insensitive) project name.
pub(crate) fn project_id(local: &mut Local<'_>, text: &str) -> Result<String, String> {
    let projects = local.call("projects.list", json!({}))?;
    resolve(
        &projects.as_array().cloned().unwrap_or_default(),
        text,
        "project",
    )
}

/// A horizon id, a unique id prefix of at least four characters, or an exact
/// (case-insensitive) horizon name; ended horizons included.
pub(crate) fn horizon_id(local: &mut Local<'_>, text: &str) -> Result<String, String> {
    let list = local.call("horizon.list", json!({"include_ended": true}))?;
    resolve(
        &list.as_array().cloned().unwrap_or_default(),
        text,
        "horizon",
    )
}

#[derive(Args)]
pub struct CheckpointArgs {
    #[command(subcommand)]
    command: Option<CheckpointCommand>,
    /// Only this horizon (id, unique id prefix or exact name)
    #[arg(long, value_name = "HORIZON")]
    horizon: Option<String>,
    #[command(flatten)]
    output: Output,
}

#[derive(Subcommand)]
pub enum CheckpointCommand {
    /// Save the review of a horizon's latest due checkpoint
    Review(ReviewArgs),
    /// List saved checkpoint reviews, newest first
    Reviews {
        /// Only this horizon
        #[arg(long, value_name = "HORIZON")]
        horizon: Option<String>,
        #[command(flatten)]
        output: Output,
    },
    /// Edit what a saved review records (note, focus, decisions, horizon decision)
    Edit(ReviewEditArgs),
    /// Delete a saved review (a successor horizon it created stays)
    #[command(alias = "delete")]
    Remove {
        /// Review id or unique id prefix
        review: String,
        #[arg(long)]
        expected_version: Option<i64>,
        #[command(flatten)]
        output: Output,
    },
}

#[derive(Args)]
pub struct ReviewArgs {
    /// Horizon id, unique id prefix or exact name
    #[arg(long, value_name = "HORIZON")]
    horizon: String,
    /// The checkpoint (horizon day; default the latest due one)
    #[arg(long, value_name = "DAY")]
    checkpoint: Option<u32>,
    /// GOAL=DECISION[:NOTE] (keep, adjust, end, replace), repeatable; GOAL
    /// is a goal id, unique id prefix or its label ("Quran", "All work");
    /// unlisted goals are kept
    #[arg(long = "decide", value_name = "GOAL=DECISION[:NOTE]")]
    decide: Vec<String>,
    /// GOAL=FLOOR/TARGET/CEILING (FLOOR and CEILING may be empty): adjust
    /// the goal's tiers from the current period, repeatable
    #[arg(long = "tiers", value_name = "GOAL=FLOOR/TARGET/CEILING")]
    tiers: Vec<String>,
    /// At the final checkpoint: renew or end the horizon
    #[arg(long, value_name = "DECISION", value_parser = ["renew", "end"])]
    horizon_decision: Option<String>,
    /// The successor's length in days (default: unchanged)
    #[arg(long, value_name = "DAYS", conflicts_with = "renew_open")]
    renew_length: Option<u32>,
    /// The successor is open-ended
    #[arg(long)]
    renew_open: bool,
    /// The review's note
    #[arg(long)]
    note: Option<String>,
    /// The project to focus on until the next review
    #[arg(long, value_name = "PROJECT")]
    focus: Option<String>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct ReviewEditArgs {
    /// Review id or unique id prefix
    review: String,
    /// Replace every decision: GOAL=DECISION[:NOTE], repeatable
    #[arg(long = "decide", value_name = "GOAL=DECISION[:NOTE]")]
    decide: Vec<String>,
    /// Remove every decision
    #[arg(long, conflicts_with = "decide")]
    clear_decisions: bool,
    #[arg(long, value_name = "DECISION", value_parser = ["renew", "end"],
          conflicts_with = "clear_horizon_decision")]
    horizon_decision: Option<String>,
    #[arg(long)]
    clear_horizon_decision: bool,
    #[arg(long, value_name = "DAYS")]
    renew_length: Option<u32>,
    #[arg(long, conflicts_with = "clear_note")]
    note: Option<String>,
    #[arg(long)]
    clear_note: bool,
    #[arg(long, value_name = "PROJECT", conflicts_with = "clear_focus")]
    focus: Option<String>,
    #[arg(long)]
    clear_focus: bool,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

pub fn checkpoint(local: &mut Local<'_>, args: CheckpointArgs) -> Result<(), String> {
    match args.command {
        None => {
            let horizon = args.horizon.map(|h| horizon_id(local, &h)).transpose()?;
            let result = local.call("checkpoint.pending", json!({"horizon_id": horizon}))?;
            print(&args.output, &result, render::checkpoint_pending)
        }
        Some(CheckpointCommand::Reviews { horizon, output }) => {
            let horizon = horizon.map(|h| horizon_id(local, &h)).transpose()?;
            let result = local.call("checkpoint.reviews", json!({"horizon_id": horizon}))?;
            print(&output, &result, render::checkpoint_reviews)
        }
        Some(CheckpointCommand::Review(a)) => review(local, a),
        Some(CheckpointCommand::Edit(a)) => review_edit(local, a),
        Some(CheckpointCommand::Remove {
            review,
            expected_version,
            output,
        }) => {
            let id = review_id(local, &review)?;
            let params = Params::default()
                .set("id", id)
                .opt("expected_version", expected_version);
            let result = local.mutate("checkpoint.remove", params.done())?;
            print(&output, &result, render::mutation)
        }
    }
}

/// A goal of the horizon by id, unique id prefix (four characters or more)
/// or label (its include list joined with " + ", or "All work").
fn goal_id(goals: &[Value], text: &str) -> Result<String, String> {
    let label = |g: &Value| g["scope_label"].as_str().unwrap_or("All work").to_owned();
    let rows: Vec<Value> = goals
        .iter()
        .map(|g| json!({"id": g["id"], "name": label(g), "ended_on": g["ends_on"]}))
        .collect();
    resolve(&rows, text, "goal of this horizon")
}

/// `FLOOR/TARGET/CEILING` with empty FLOOR or CEILING for none.
fn tiers(text: &str) -> Result<(Value, Value, Value), String> {
    let parts: Vec<&str> = text.split('/').map(str::trim).collect();
    let [floor, target, ceiling] = parts.as_slice() else {
        return Err(format!("{text:?} is not FLOOR/TARGET/CEILING"));
    };
    let number = |s: &str| -> Result<Value, String> {
        if s.is_empty() || s == "-" {
            return Ok(Value::Null);
        }
        s.parse::<f64>()
            .map(|n| json!(n))
            .map_err(|_| format!("{s:?} is not a number"))
    };
    let target = number(target)?;
    if target.is_null() {
        return Err("--tiers needs a TARGET".into());
    }
    Ok((number(floor)?, target, number(ceiling)?))
}

/// The `--decide` and `--tiers` lists as decisions on the horizon's goals.
fn decisions(
    local: &mut Local<'_>,
    horizon: &str,
    decide: &[String],
    tier_list: &[String],
) -> Result<Value, String> {
    let detail = local.call("horizon.get", json!({"id": horizon, "include_ended": true}))?;
    let goals = detail["goals"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<Value> = Vec::new();
    for text in decide {
        let (goal, rest) = text
            .split_once('=')
            .ok_or_else(|| format!("{text:?} is not GOAL=DECISION[:NOTE]"))?;
        let (decision, note) = match rest.split_once(':') {
            Some((d, n)) => (d.trim(), Some(n.trim())),
            None => (rest.trim(), None),
        };
        let id = goal_id(&goals, goal.trim())?;
        let mut d = json!({"goal_id": id, "decision": decision});
        if let Some(note) = note.filter(|n| !n.is_empty()) {
            d["note"] = json!(note);
        }
        out.push(d);
    }
    for text in tier_list {
        let (goal, rest) = text
            .split_once('=')
            .ok_or_else(|| format!("{text:?} is not GOAL=FLOOR/TARGET/CEILING"))?;
        let id = goal_id(&goals, goal.trim())?;
        let (floor, target, ceiling) = tiers(rest)?;
        let index = match out.iter().position(|d| d["goal_id"] == id.as_str()) {
            Some(i) => i,
            None => {
                out.push(json!({"goal_id": id, "decision": "adjust"}));
                out.len() - 1
            }
        };
        let d = &mut out[index];
        d["floor"] = floor;
        d["target"] = target;
        d["ceiling"] = ceiling;
    }
    Ok(Value::Array(out))
}

fn review(local: &mut Local<'_>, a: ReviewArgs) -> Result<(), String> {
    let horizon = horizon_id(local, &a.horizon)?;
    let checkpoint = match a.checkpoint {
        Some(c) => c,
        None => {
            let pending = local.call("checkpoint.pending", json!({"horizon_id": horizon}))?;
            pending["horizons"][0]["checkpoint"]
                .as_u64()
                .ok_or("no checkpoint of this horizon is due for review")? as u32
        }
    };
    let decisions = decisions(local, &horizon, &a.decide, &a.tiers)?;
    let focus = a.focus.map(|f| project_id(local, &f)).transpose()?;
    let mut params = Params::default()
        .set("horizon_id", horizon)
        .set("checkpoint", checkpoint)
        .set("decisions", decisions)
        .opt("horizon_decision", a.horizon_decision)
        .opt("renew_length_days", a.renew_length)
        .opt("note", a.note)
        .opt("focus_project_id", focus);
    if a.renew_open {
        params = params.set("renew_open", true);
    }
    let result = local.mutate("checkpoint.review", params.done())?;
    print(&a.output, &result, render::mutation)
}

/// A review id or a unique id prefix of at least four characters.
fn review_id(local: &mut Local<'_>, text: &str) -> Result<String, String> {
    let list = local.call("checkpoint.reviews", json!({}))?;
    let rows = list.as_array().cloned().unwrap_or_default();
    let matches: Vec<_> = rows
        .iter()
        .filter_map(|r| r["id"].as_str())
        .filter(|id| *id == text || (text.len() >= 4 && id.starts_with(text)))
        .collect();
    match matches.as_slice() {
        [id] => Ok((*id).to_owned()),
        [] => Err(format!("no checkpoint review {text:?}")),
        _ => Err(format!("{text:?} names more than one review; use its id")),
    }
}

fn review_edit(local: &mut Local<'_>, a: ReviewEditArgs) -> Result<(), String> {
    let id = review_id(local, &a.review)?;
    let mut params = Params::default()
        .set("id", id.clone())
        .opt("horizon_decision", a.horizon_decision)
        .opt("renew_length_days", a.renew_length)
        .opt("note", a.note)
        .opt("expected_version", a.expected_version);
    if !a.decide.is_empty() {
        let reviews = local.call("checkpoint.reviews", json!({}))?;
        let horizon = reviews
            .as_array()
            .and_then(|r| r.iter().find(|r| r["id"] == id.as_str()))
            .and_then(|r| r["horizon_id"].as_str())
            .unwrap_or_default()
            .to_owned();
        params = params.set("decisions", decisions(local, &horizon, &a.decide, &[])?);
    }
    if a.clear_decisions {
        params = params.set("decisions", json!([]));
    }
    if a.clear_horizon_decision {
        params = params.set("horizon_decision", Value::Null);
    }
    if a.clear_note {
        params = params.set("note", Value::Null);
    }
    if let Some(focus) = a.focus {
        params = params.set("focus_project_id", project_id(local, &focus)?);
    }
    if a.clear_focus {
        params = params.set("focus_project_id", Value::Null);
    }
    let result = local.mutate("checkpoint.edit", params.done())?;
    print(&a.output, &result, render::mutation)
}
