//! The horizon, project membership and their reads.
use crate::{
    dispatcher::{Call, Context, parse, to_value},
    error::RpcError,
    methods::Changed,
    writes::mutate,
};
use salah_core::{
    day,
    goals::parse_day,
    horizon::{self, MemberTarget, MembershipChanges, NewMembership, Written},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Get {
    #[serde(default)]
    include_left: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    op_id: String,
    start_day: Option<String>,
    block_days: Option<u32>,
    expected_version: Option<i64>,
}

#[derive(Deserialize)]
struct Join {
    op_id: String,
    #[serde(flatten)]
    membership: NewMembership,
}

#[derive(Deserialize)]
struct Edit {
    op_id: String,
    #[serde(flatten)]
    target: MemberTarget,
    expected_version: Option<i64>,
    #[serde(flatten)]
    changes: MembershipChanges,
}

#[derive(Deserialize)]
struct Leave {
    op_id: String,
    #[serde(flatten)]
    target: MemberTarget,
    expected_version: Option<i64>,
}

fn changed(written: Written) -> Changed {
    Changed {
        horizons: written.horizon.into_iter().collect(),
        memberships: written.memberships,
        deleted: written.removed,
        ..Changed::default()
    }
}

pub(crate) fn get(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Get = parse(call.params)?;
    let today = day::current(&ctx.config.load()?, ctx.now())?;
    to_value(horizon::get(ctx.store, today, p.include_left)?)
}

pub(crate) fn set(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Set = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let today = day::current(&ctx.config.load()?, now)?;
    let start = p
        .start_day
        .as_deref()
        .map(|s| parse_day("start_day", s))
        .transpose()?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(changed(horizon::set(
            tx,
            start,
            p.block_days,
            p.expected_version,
            now,
            today,
            ids,
        )?))
    })
}

pub(crate) fn join(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Join = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            memberships: vec![horizon::join(tx, p.membership.clone(), now, today, ids)?],
            ..Changed::default()
        })
    })
}

pub(crate) fn edit(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Edit = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            memberships: vec![horizon::edit(
                tx,
                &p.target,
                p.changes.clone(),
                p.expected_version,
                now,
            )?],
            ..Changed::default()
        })
    })
}

pub(crate) fn leave(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Leave = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(changed(horizon::leave(
            tx,
            &p.target,
            p.expected_version,
            now,
            today,
        )?))
    })
}
