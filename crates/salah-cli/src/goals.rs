//! Human goal commands use the same mutation and reporting paths as RPC.
use crate::{
    local::Local,
    render,
    tracking::{Output, Params, print},
};
use clap::{Args, Subcommand};
use serde_json::json;

#[derive(Subcommand)]
pub enum GoalCommand {
    /// List goals and their progress on a tracking day
    List {
        #[arg(long, value_name = "YYYY-MM-DD")]
        at: Option<String>,
        #[arg(long)]
        include_ended: bool,
        #[command(flatten)]
        output: Output,
    },
    /// Set a daily, weekly or monthly minutes or metric goal
    Add(Add),
    /// Set the tiers from the current period on (past periods keep theirs)
    Edit {
        #[command(flatten)]
        goal: GoalId,
        #[command(flatten)]
        tiers: TierArgs,
    },
    /// End an active goal
    End(GoalId),
    /// Remove a goal during its first period
    Remove(GoalId),
    /// Show each period's value, state and tiers
    History {
        id: String,
        #[arg(long, value_name = "YYYY-MM-DD")]
        from: String,
        #[arg(long, value_name = "YYYY-MM-DD")]
        to: String,
        #[command(flatten)]
        output: Output,
    },
}

#[derive(Args)]
pub struct GoalId {
    id: String,
    #[arg(long)]
    expected_version: Option<i64>,
    #[command(flatten)]
    output: Output,
}

impl GoalId {
    fn params(&self) -> Params {
        Params::default()
            .set("id", self.id.as_str())
            .opt("expected_version", self.expected_version)
    }
}

/// Floor (at_least only, optional), target (the standard) and optional ceiling.
#[derive(Args)]
pub struct TierArgs {
    #[arg(long)]
    floor: Option<f64>,
    #[arg(long)]
    target: f64,
    #[arg(long)]
    ceiling: Option<f64>,
}

impl TierArgs {
    fn add_to(self, params: Params) -> Params {
        params
            .opt("floor", self.floor)
            .set("target", self.target)
            .opt("ceiling", self.ceiling)
    }
}

#[derive(Args)]
pub struct Add {
    #[arg(long,value_parser=["day","week","month"])]
    period: String,
    #[command(flatten)]
    tiers: TierArgs,
    /// Omit for a minutes target
    #[arg(long, value_name = "ID")]
    metric: Option<String>,
    #[arg(long,value_parser=["at_least","at_most"])]
    direction: Option<String>,
    #[arg(long, group = "scope", value_name = "ID")]
    project: Option<String>,
    #[arg(long, group = "scope", value_name = "ID")]
    epic: Option<String>,
    #[arg(long, group = "scope", value_name = "ID")]
    item: Option<String>,
    #[command(flatten)]
    output: Output,
}

pub fn goal(local: &mut Local<'_>, command: GoalCommand) -> Result<(), String> {
    let (method, params, output) = match command {
        GoalCommand::List {
            at,
            include_ended,
            output,
        } => {
            let params = Params::default()
                .opt("at", at)
                .set("include_ended", include_ended);
            let result = local.call("goals.list", params.done())?;
            return print(&output, &result, render::goals);
        }
        GoalCommand::History {
            id,
            from,
            to,
            output,
        } => {
            let result = local.call("goals.history", json!({"id":id,"from":from,"to":to}))?;
            return print(&output, &result, render::goal_history);
        }
        GoalCommand::Add(a) => {
            let item = a.item.as_deref().map(|id| local.item_id(id)).transpose()?;
            let params = a
                .tiers
                .add_to(Params::default().set("period", a.period))
                .opt("project_id", a.project)
                .opt("epic_id", a.epic)
                .opt("item_id", item)
                .opt("metric_id", a.metric)
                .opt("direction", a.direction);
            ("goal.add", params, a.output)
        }
        GoalCommand::Edit { goal, tiers } => {
            ("goal.edit", tiers.add_to(goal.params()), goal.output)
        }
        GoalCommand::End(goal) => ("goal.end", goal.params(), goal.output),
        GoalCommand::Remove(goal) => ("goal.remove", goal.params(), goal.output),
    };
    let result = local.mutate(method, params.done())?;
    print(&output, &result, render::mutation)
}
