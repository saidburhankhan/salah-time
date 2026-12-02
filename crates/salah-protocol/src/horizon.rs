//! The horizon, project membership and their reads.
use crate::{
    dispatcher::{Call, Context, parse, to_value},
    error::RpcError,
    methods::Changed,
    writes::mutate,
};
use salah_core::{
    checkpoints::{self, NewReview},
    day,
    goals::parse_day,
    horizon::{self, MemberTarget, MembershipChanges, NewMembership, Written},
    reports,
};
use salah_domain::horizon::Reason;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportDay {
    #[serde(default)]
    day: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportWeek {
    #[serde(default)]
    week: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Excuse {
    op_id: String,
    #[serde(default)]
    day: Option<String>,
    reason: Reason,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    expected_version: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unexcuse {
    op_id: String,
    #[serde(default)]
    day: Option<String>,
    #[serde(default)]
    expected_version: Option<i64>,
}

fn day_or(
    field: &'static str,
    value: Option<&str>,
    today: chrono::NaiveDate,
) -> Result<chrono::NaiveDate, RpcError> {
    Ok(value
        .map(|s| parse_day(field, s))
        .transpose()?
        .unwrap_or(today))
}

pub(crate) fn report_day(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReportDay = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    let date = day_or("day", p.day.as_deref(), today)?;
    to_value(reports::day(ctx.store, &config, date, today)?)
}

pub(crate) fn report_week(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReportWeek = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    let date = day_or("week", p.week.as_deref(), today)?;
    to_value(reports::week(ctx.store, &config, date, today)?)
}

pub(crate) fn excuse(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Excuse = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let today = day::current(&ctx.config.load()?, now)?;
    let date = day_or("day", p.day.as_deref(), today)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            excused_days: vec![horizon::excuse(
                tx,
                date,
                p.reason,
                p.note.clone(),
                p.expected_version,
                now,
                ids,
            )?],
            ..Changed::default()
        })
    })
}

pub(crate) fn unexcuse(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Unexcuse = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    let date = day_or("day", p.day.as_deref(), today)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            deleted: vec![horizon::unexcuse(tx, date, p.expected_version, now)?],
            ..Changed::default()
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Colours {
    from: String,
    to: String,
}

pub(crate) fn colours(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Colours = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    let from = parse_day("from", &p.from)?;
    let to = parse_day("to", &p.to)?;
    to_value(reports::colours(ctx.store, &config, from, to, today)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportMonth {
    #[serde(default)]
    month: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportBlock {
    #[serde(default)]
    block: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
struct Review {
    op_id: String,
    #[serde(flatten)]
    review: NewReview,
}

pub(crate) fn report_month(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReportMonth = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    let month = p
        .month
        .as_deref()
        .map(reports::parse_month)
        .transpose()?
        .unwrap_or(today);
    to_value(reports::month(ctx.store, &config, month, today)?)
}

pub(crate) fn report_block(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReportBlock = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    to_value(reports::block(ctx.store, &config, p.block, today)?)
}

pub(crate) fn report_horizon(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let _: Empty = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    to_value(reports::horizon(ctx.store, &config, today)?)
}

pub(crate) fn checkpoint_pending(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let _: Empty = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    to_value(checkpoints::pending(ctx.store, &config, today)?)
}

pub(crate) fn checkpoint_reviews(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let _: Empty = parse(call.params)?;
    to_value(checkpoints::reviews(ctx.store)?)
}

pub(crate) fn checkpoint_review(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Review = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        let written = checkpoints::review(tx, p.review.clone(), now, today, ids)?;
        Ok(Changed {
            checkpoint_reviews: vec![written.review],
            memberships: written.memberships,
            ..Changed::default()
        })
    })
}
