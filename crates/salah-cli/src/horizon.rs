//! The horizon and project membership commands, through the same protocol
//! methods as every client.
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
    /// Also list member spans that have left the horizon
    #[arg(long)]
    include_left: bool,
    #[command(flatten)]
    output: Output,
}

#[derive(Subcommand)]
pub enum HorizonCommand {
    /// Create the horizon, or move its start before Day 1
    Set(SetArgs),
}

#[derive(Args)]
pub struct SetArgs {
    /// Day 1 of the horizon
    #[arg(long, value_name = "YYYY-MM-DD")]
    start: Option<String>,
    /// Days per block (7-365, default 100)
    #[arg(long, value_name = "N")]
    block_days: Option<u32>,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

/// The goal's length: a number of days or open-ended (the default).
#[derive(Args)]
pub struct LengthArgs {
    /// Goal length in days (1-36500)
    #[arg(long, value_name = "DAYS", conflicts_with = "open")]
    length: Option<u32>,
    /// An open-ended goal: checkpoints every interval, no final one
    #[arg(long)]
    open: bool,
}

#[derive(Args)]
pub struct JoinArgs {
    /// Project id, unique id prefix or exact name
    project: String,
    /// growth, maintenance, process or limit
    #[arg(long = "type", value_name = "KIND",
          value_parser = ["growth", "maintenance", "process", "limit"])]
    kind: String,
    #[command(flatten)]
    length: LengthArgs,
    /// Goal days between checkpoints (default 100)
    #[arg(long, value_name = "DAYS")]
    every: Option<u32>,
    /// What the goal should achieve, tested at checkpoints
    #[arg(long)]
    outcome: Option<String>,
    /// The goal's day 1 (default today, or Day 1 of the horizon if later)
    #[arg(long, value_name = "YYYY-MM-DD")]
    from: Option<String>,
    #[arg(long)]
    position: Option<i64>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct MembershipEditArgs {
    /// Project id, unique id prefix or exact name
    project: String,
    #[arg(long = "type", value_name = "KIND",
          value_parser = ["growth", "maintenance", "process", "limit"])]
    kind: Option<String>,
    #[command(flatten)]
    length: LengthArgs,
    #[arg(long, value_name = "DAYS")]
    every: Option<u32>,
    #[arg(long, conflicts_with = "clear_outcome")]
    outcome: Option<String>,
    #[arg(long)]
    clear_outcome: bool,
    #[arg(long)]
    position: Option<i64>,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

#[derive(Args)]
pub struct LeaveArgs {
    /// Project id, unique id prefix or exact name
    project: String,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

pub fn horizon(local: &mut Local<'_>, args: HorizonArgs) -> Result<(), String> {
    match args.command {
        None => {
            let result = local.call("horizon.get", json!({"include_left": args.include_left}))?;
            print(&args.output, &result, render::horizon)
        }
        Some(HorizonCommand::Set(a)) => {
            let params = Params::default()
                .opt("start_day", a.start)
                .opt("block_days", a.block_days)
                .opt("expected_version", a.expected_version);
            let result = local.mutate("horizon.set", params.done())?;
            print(&a.output, &result, render::mutation)
        }
    }
}

/// A project id, a unique id prefix of at least four characters, or an
/// exact (case-insensitive) project name.
fn project_id(local: &mut Local<'_>, text: &str) -> Result<String, String> {
    let projects = local.call("projects.list", json!({}))?;
    let rows = projects.as_array().cloned().unwrap_or_default();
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
    match (named.as_slice(), prefixed.as_slice()) {
        ([p], _) | ([], [p]) => Ok(id(p)),
        ([], []) => Err(format!("no project {text:?}")),
        _ => Err(format!("{text:?} names more than one project; use its id")),
    }
}

fn length(params: Params, length: LengthArgs) -> Params {
    if length.open {
        params.set("length_days", Value::Null)
    } else {
        params.opt("length_days", length.length)
    }
}

pub fn join(local: &mut Local<'_>, a: JoinArgs) -> Result<(), String> {
    let project = project_id(local, &a.project)?;
    let params = length(
        Params::default()
            .set("project_id", project)
            .set("kind", a.kind),
        a.length,
    )
    .opt("checkpoint_every", a.every)
    .opt("outcome", a.outcome)
    .opt("joined_on", a.from)
    .opt("position", a.position);
    let result = local.mutate("project.join", params.done())?;
    print(&a.output, &result, render::mutation)
}

pub fn membership_edit(local: &mut Local<'_>, a: MembershipEditArgs) -> Result<(), String> {
    let project = project_id(local, &a.project)?;
    let mut params = length(
        Params::default()
            .set("project_id", project)
            .opt("kind", a.kind),
        a.length,
    )
    .opt("checkpoint_every", a.every)
    .opt("outcome", a.outcome)
    .opt("position", a.position)
    .opt("expected_version", a.expected_version);
    if a.clear_outcome {
        params = params.set("outcome", Value::Null);
    }
    let result = local.mutate("project.membership_edit", params.done())?;
    print(&a.output, &result, render::mutation)
}

pub fn leave(local: &mut Local<'_>, a: LeaveArgs) -> Result<(), String> {
    let project = project_id(local, &a.project)?;
    let params = Params::default()
        .set("project_id", project)
        .opt("expected_version", a.expected_version);
    let result = local.mutate("project.leave", params.done())?;
    print(&a.output, &result, render::mutation)
}
