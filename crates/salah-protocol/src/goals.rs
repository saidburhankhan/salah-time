//! Goal queries and replayable mutations.
use crate::{
    dispatcher::{Call, Context, parse, to_value},
    error::RpcError,
    methods::{Changed, RemoveParams},
    writes::mutate,
};
use salah_core::{
    day,
    goals::{self, GoalEdit, NewGoal, Tiers, parse_day},
    items::ItemView,
};
use salah_domain::{error::Error, goal::Target};
use serde::Deserialize;
use serde_json::Value;

/// One scope target: exactly one of `project_id`, `epic_id`, `item_id` (a
/// routine).
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetParam {
    project_id: Option<String>,
    epic_id: Option<String>,
    item_id: Option<String>,
}

impl TargetParam {
    fn target(self, field: &'static str) -> Result<Option<Target>, Error> {
        match (self.project_id, self.epic_id, self.item_id) {
            (Some(id), None, None) => Ok(Some(Target::project(id))),
            (None, Some(id), None) => Ok(Some(Target::epic(id))),
            (None, None, Some(id)) => Ok(Some(Target::routine(id))),
            (None, None, None) => Ok(None),
            _ => Err(Error::validation(
                field,
                "each entry names exactly one of project_id, epic_id or item_id",
            )),
        }
    }
}

fn targets(
    list: Option<Vec<TargetParam>>,
    field: &'static str,
) -> Result<Option<Vec<Target>>, Error> {
    list.map(|l| {
        l.into_iter()
            .map(|t| {
                t.target(field)?.ok_or_else(|| {
                    Error::validation(
                        field,
                        "each entry names exactly one of project_id, epic_id or item_id",
                    )
                })
            })
            .collect()
    })
    .transpose()
}

#[derive(Deserialize)]
struct List {
    at: Option<String>,
    #[serde(default)]
    include_ended: bool,
}
#[derive(Deserialize)]
struct History {
    id: String,
    from: String,
    to: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    op_id: String,
    /// The horizon that contains the goal.
    horizon_id: String,
    kind: Option<salah_domain::horizon::Kind>,
    /// Shorthand for a one-entry `include` list.
    project_id: Option<String>,
    epic_id: Option<String>,
    item_id: Option<String>,
    include: Option<Vec<TargetParam>>,
    /// Count all work (minus `exclude`); without it and without `include`
    /// the goal counts every project of its horizon.
    #[serde(default)]
    all_work: bool,
    exclude: Option<Vec<TargetParam>>,
    metric_id: Option<String>,
    period: salah_domain::goal::Period,
    #[serde(default)]
    direction: salah_domain::goal::Direction,
    floor: Option<f64>,
    target: f64,
    ceiling: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    op_id: String,
    id: String,
    floor: Option<f64>,
    target: Option<f64>,
    ceiling: Option<f64>,
    include: Option<Vec<TargetParam>>,
    exclude: Option<Vec<TargetParam>>,
    /// `null` clears the kind.
    #[serde(default, deserialize_with = "salah_core::nullable")]
    kind: Option<Option<salah_domain::horizon::Kind>>,
    expected_version: Option<i64>,
}

pub(crate) fn list(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: List = parse(call.params)?;
    let config = ctx.config.load()?;
    let at = match p.at {
        Some(s) => parse_day("at", &s)?,
        None => day::current(&config, ctx.now())?,
    };
    to_value(goals::list(ctx.store, &config, at, p.include_ended)?)
}
pub(crate) fn history(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: History = parse(call.params)?;
    let today = day::current(&ctx.config.load()?, ctx.now())?;
    to_value(goals::history(
        ctx.store,
        &p.id,
        parse_day("from", &p.from)?,
        parse_day("to", &p.to)?,
        today,
    )?)
}
pub(crate) fn add(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Add = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let config = ctx.config.load()?;
    let today = day::current(&config, now)?;
    let single = TargetParam {
        project_id: p.project_id,
        epic_id: p.epic_id,
        item_id: p.item_id,
    }
    .target("scope")
    .map_err(|_| Error::validation("scope", "choose at most one goal scope"))?;
    let include = match (single, targets(p.include, "include")?) {
        (Some(_), Some(_)) => {
            return Err(Error::validation(
                "include",
                "give include, or one of project_id / epic_id / item_id",
            )
            .into());
        }
        (Some(t), None) => Some(vec![t]),
        (None, list) => list,
    };
    let new = NewGoal {
        horizon_id: p.horizon_id,
        kind: p.kind,
        include,
        all_work: p.all_work,
        exclude: targets(p.exclude, "exclude")?,
        metric_id: p.metric_id,
        period: p.period,
        direction: p.direction,
        tiers: Tiers {
            floor: p.floor,
            target: p.target,
            ceiling: p.ceiling,
        },
    };
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        let added = goals::add(tx, &config, new.clone(), now, today, ids)?;
        Ok(Changed {
            goals: vec![added.goal],
            items: added
                .routine
                .map(|item| ItemView::new(tx, item, today))
                .transpose()?
                .into_iter()
                .collect(),
            horizons: added.horizon.into_iter().collect(),
            ..Changed::default()
        })
    })
}
pub(crate) fn edit(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Edit = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    let tiers = match p.target {
        Some(target) => Some(Tiers {
            floor: p.floor,
            target,
            ceiling: p.ceiling,
        }),
        None if p.floor.is_some() || p.ceiling.is_some() => {
            return Err(Error::validation("target", "a tier edit gives the full tier").into());
        }
        None => None,
    };
    let changes = GoalEdit {
        kind: p.kind,
        tiers,
        include: targets(p.include, "include")?,
        exclude: targets(p.exclude, "exclude")?,
    };
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        let edited = goals::edit(tx, &p.id, changes.clone(), p.expected_version, now, today)?;
        Ok(Changed {
            goals: vec![edited.goal],
            horizons: edited.horizon.into_iter().collect(),
            ..Changed::default()
        })
    })
}
pub(crate) fn end(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: RemoveParams = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            goals: vec![goals::end(tx, &p.id, p.expected_version, today, now)?],
            ..Changed::default()
        })
    })
}
pub(crate) fn remove(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: RemoveParams = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        goals::remove(tx, &p.id, p.expected_version, today, now)?;
        Ok(Changed {
            deleted: vec![p.id.clone()],
            ..Changed::default()
        })
    })
}
