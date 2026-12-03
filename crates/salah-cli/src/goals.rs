//! Human goal commands use the same mutation and reporting paths as RPC.
use crate::{
    local::Local,
    render,
    tracking::{Output, Params, print},
};
use clap::{Args, Subcommand};
use serde_json::{Value, json};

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
    /// Set a daily, weekly or monthly minutes or metric goal in a horizon
    Add(Add),
    /// Set the tiers and/or what the goal counts from the current period on
    /// (past periods keep theirs), or its kind
    Edit {
        #[command(flatten)]
        goal: GoalId,
        #[command(flatten)]
        tiers: EditTiers,
        #[command(flatten)]
        scope: EditScope,
        /// growth, maintenance, process or limit
        #[arg(long, value_name = "KIND", conflicts_with = "clear_kind",
              value_parser = ["growth", "maintenance", "process", "limit"])]
        kind: Option<String>,
        /// Clear the goal's kind
        #[arg(long)]
        clear_kind: bool,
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

/// A tier edit gives the full tier; omit `--target` to change only the scope.
#[derive(Args)]
pub struct EditTiers {
    #[arg(long, requires = "target")]
    floor: Option<f64>,
    #[arg(long)]
    target: Option<f64>,
    #[arg(long, requires = "target")]
    ceiling: Option<f64>,
}

/// Scope targets: `project:NAME|ID`, `epic:NAME|ID`, `routine:ID` (a bare
/// value is a project).
#[derive(Args)]
pub struct EditScope {
    /// Count this project, epic or routine too (repeatable)
    #[arg(long, value_name = "KIND:NAME")]
    include: Vec<String>,
    /// Leave this project, epic or routine out (repeatable)
    #[arg(long, value_name = "KIND:NAME")]
    exclude: Vec<String>,
    /// Drop this target from both lists (repeatable)
    #[arg(long, value_name = "KIND:NAME")]
    remove: Vec<String>,
    /// Count all work: clear the include list
    #[arg(long, conflicts_with = "include")]
    all_work: bool,
    /// Clear the exclude list
    #[arg(long, conflicts_with = "exclude")]
    no_exclude: bool,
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
    /// The horizon that contains the goal (id, unique id prefix or exact name)
    #[arg(long, value_name = "HORIZON")]
    horizon: String,
    /// growth, maintenance, process or limit
    #[arg(long, value_name = "KIND",
          value_parser = ["growth", "maintenance", "process", "limit"])]
    kind: Option<String>,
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
    /// Count this project, epic or routine (repeatable; none and no
    /// `--all-work`: every project of the horizon). A project not on the
    /// horizon is added to it.
    #[arg(long, value_name = "KIND:NAME", conflicts_with = "scope")]
    include: Vec<String>,
    /// Count all work (minus `--exclude`)
    #[arg(long, conflicts_with_all = ["scope", "include"])]
    all_work: bool,
    /// Leave this project, epic or routine out (repeatable). An all-work goal
    /// without `--exclude` leaves out the projects excluded from all work.
    #[arg(long, value_name = "KIND:NAME")]
    exclude: Vec<String>,
    /// Count truly all work: no prefilled exclusions (implies `--all-work`)
    #[arg(long, conflicts_with_all = ["exclude", "scope", "include"])]
    no_exclude: bool,
    #[command(flatten)]
    output: Output,
}

/// `{"project_id"|"epic_id"|"item_id": id}` for `KIND:NAME` (a bare value is
/// a project). Projects and epics resolve by id, id prefix or name; routines
/// by id or id prefix.
fn target(local: &mut Local<'_>, text: &str) -> Result<Value, String> {
    let (kind, name) = text.split_once(':').unwrap_or(("project", text));
    let name = name.trim();
    Ok(match kind.trim() {
        "project" => json!({"project_id": crate::horizon::project_id(local, name)?}),
        "epic" => {
            let epics = local.call("epics.list", json!({"include_paused": true}))?;
            let id = crate::horizon::resolve(
                &epics.as_array().cloned().unwrap_or_default(),
                name,
                "epic",
            )?;
            json!({"epic_id": id})
        }
        "routine" | "item" => json!({"item_id": local.item_id(name)?}),
        other => {
            return Err(format!(
                "unknown scope kind {other:?}; use project:, epic: or routine:"
            ));
        }
    })
}

fn targets(local: &mut Local<'_>, list: &[String]) -> Result<Vec<Value>, String> {
    list.iter().map(|t| target(local, t)).collect()
}

/// A view's scope list as request entries.
fn current(list: &Value) -> Vec<Value> {
    rows(list)
        .iter()
        .map(|t| {
            let key = match t["kind"].as_str() {
                Some("epic") => "epic_id",
                Some("routine") => "item_id",
                _ => "project_id",
            };
            json!({ key: t["id"] })
        })
        .collect()
}

fn rows(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

/// A full replacement scope list, or `None` to leave it alone.
type Lists = Option<Vec<Value>>;

/// The full include and exclude lists after an edit, or `None` for lists the
/// edit leaves alone.
fn edited_scope(local: &mut Local<'_>, id: &str, s: &EditScope) -> Result<(Lists, Lists), String> {
    if s.include.is_empty()
        && s.exclude.is_empty()
        && s.remove.is_empty()
        && !s.all_work
        && !s.no_exclude
    {
        return Ok((None, None));
    }
    let list = local.call("goals.list", json!({"include_ended": true}))?;
    let goal = rows(&list)
        .into_iter()
        .find(|g| g["id"] == id)
        .ok_or_else(|| format!("no active goal {id:?}"))?;
    let mut include = if s.all_work {
        vec![]
    } else {
        current(&goal["scope"]["include"])
    };
    let mut exclude = if s.no_exclude {
        vec![]
    } else {
        current(&goal["scope"]["exclude"])
    };
    let removed = targets(local, &s.remove)?;
    let added = targets(local, &s.include)?;
    let left_out = targets(local, &s.exclude)?;
    include.retain(|t| !removed.contains(t) && !left_out.contains(t));
    exclude.retain(|t| !removed.contains(t) && !added.contains(t));
    for t in added {
        if !include.contains(&t) {
            include.push(t);
        }
    }
    for t in left_out {
        if !exclude.contains(&t) {
            exclude.push(t);
        }
    }
    Ok((Some(include), Some(exclude)))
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
            let horizon = crate::horizon::horizon_id(local, &a.horizon)?;
            let include = targets(local, &a.include)?;
            let exclude = targets(local, &a.exclude)?;
            let mut params = a
                .tiers
                .add_to(
                    Params::default()
                        .set("horizon_id", horizon)
                        .set("period", a.period),
                )
                .opt("kind", a.kind)
                .opt("project_id", a.project)
                .opt("epic_id", a.epic)
                .opt("item_id", item)
                .opt("metric_id", a.metric)
                .opt("direction", a.direction);
            if !include.is_empty() {
                params = params.set("include", include);
            }
            if a.all_work || a.no_exclude {
                params = params.set("all_work", true);
            }
            if !exclude.is_empty() || a.no_exclude {
                params = params.set("exclude", exclude);
            }
            ("goal.add", params, a.output)
        }
        GoalCommand::Edit {
            goal,
            tiers,
            scope,
            kind,
            clear_kind,
        } => {
            let mut params = goal.params().opt("kind", kind);
            if clear_kind {
                params = params.set("kind", Value::Null);
            }
            if let Some(target) = tiers.target {
                params = params
                    .opt("floor", tiers.floor)
                    .set("target", target)
                    .opt("ceiling", tiers.ceiling);
            }
            let (include, exclude) = edited_scope(local, &goal.id, &scope)?;
            params = params.opt("include", include).opt("exclude", exclude);
            ("goal.edit", params, goal.output)
        }
        GoalCommand::End(goal) => ("goal.end", goal.params(), goal.output),
        GoalCommand::Remove(goal) => ("goal.remove", goal.params(), goal.output),
    };
    let result = local.mutate(method, params.done())?;
    print(&output, &result, render::mutation)
}
