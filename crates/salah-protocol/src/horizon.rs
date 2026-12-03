//! Horizons, projects attached to them, checkpoint reviews and the reports.
use crate::{
    dispatcher::{Call, Context, parse, to_value},
    error::RpcError,
    methods::Changed,
    writes::mutate,
};
use salah_core::{
    checkpoints::{self, NewReview, ReviewChanges},
    day,
    goals::parse_day,
    horizon::{
        self, HorizonChanges, MemberTarget, MembershipChanges, NewHorizon, NewMembership, Written,
    },
    reports,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    #[serde(default)]
    include_ended: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Get {
    id: String,
    #[serde(default)]
    include_left: bool,
}

#[derive(Deserialize)]
struct Add {
    op_id: String,
    #[serde(flatten)]
    horizon: NewHorizon,
}

#[derive(Deserialize)]
struct Edit {
    op_id: String,
    id: String,
    expected_version: Option<i64>,
    #[serde(flatten)]
    changes: HorizonChanges,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    op_id: String,
    id: String,
    #[serde(default)]
    ended_on: Option<String>,
    #[serde(default)]
    expected_version: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    op_id: String,
    id: String,
    #[serde(default)]
    expected_version: Option<i64>,
}

#[derive(Deserialize)]
struct Join {
    op_id: String,
    #[serde(flatten)]
    membership: NewMembership,
}

#[derive(Deserialize)]
struct MembershipEdit {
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
        horizons: written.horizons,
        memberships: written.memberships,
        deleted: written.removed,
        ..Changed::default()
    }
}

pub(crate) fn list(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: List = parse(call.params)?;
    let today = day::current(&ctx.config.load()?, ctx.now())?;
    to_value(horizon::list(ctx.store, today, p.include_ended)?)
}

pub(crate) fn get(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Get = parse(call.params)?;
    let today = day::current(&ctx.config.load()?, ctx.now())?;
    to_value(horizon::get(ctx.store, &p.id, today, p.include_left)?)
}

pub(crate) fn add(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Add = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            horizons: vec![horizon::add(tx, p.horizon.clone(), now, ids)?],
            ..Changed::default()
        })
    })
}

pub(crate) fn edit(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Edit = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(changed(horizon::edit(
            tx,
            &p.id,
            p.changes.clone(),
            p.expected_version,
            now,
        )?))
    })
}

pub(crate) fn end(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: End = parse(call.params)?;
    let now = ctx.now();
    let today = day::current(&ctx.config.load()?, now)?;
    let ended_on = p
        .ended_on
        .as_deref()
        .map(|s| parse_day("ended_on", s))
        .transpose()?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(changed(horizon::end(
            tx,
            &p.id,
            ended_on,
            p.expected_version,
            now,
            today,
        )?))
    })
}

pub(crate) fn remove(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Remove = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(changed(horizon::remove(
            tx,
            &p.id,
            p.expected_version,
            now,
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

pub(crate) fn membership_edit(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: MembershipEdit = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            memberships: vec![horizon::edit_membership(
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

pub(crate) fn membership_remove(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Leave = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            deleted: vec![horizon::remove_membership(
                tx,
                &p.target,
                p.expected_version,
                now,
            )?],
            ..Changed::default()
        })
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
    horizon_id: String,
    #[serde(default)]
    block: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportHorizon {
    horizon_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ByHorizon {
    #[serde(default)]
    horizon_id: Option<String>,
}

#[derive(Deserialize)]
struct Review {
    op_id: String,
    #[serde(flatten)]
    review: NewReview,
}

#[derive(Deserialize)]
struct ReviewEdit {
    op_id: String,
    id: String,
    expected_version: Option<i64>,
    #[serde(flatten)]
    changes: ReviewChanges,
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
    to_value(reports::block(
        ctx.store,
        &config,
        &p.horizon_id,
        p.block,
        today,
    )?)
}

pub(crate) fn report_horizon(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReportHorizon = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    to_value(reports::horizon(ctx.store, &config, &p.horizon_id, today)?)
}

pub(crate) fn checkpoint_pending(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ByHorizon = parse(call.params)?;
    let config = ctx.config.load()?;
    let today = day::current(&config, ctx.now())?;
    to_value(checkpoints::pending(
        ctx.store,
        &config,
        today,
        p.horizon_id.as_deref(),
    )?)
}

pub(crate) fn checkpoint_reviews(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ByHorizon = parse(call.params)?;
    to_value(checkpoints::reviews(ctx.store, p.horizon_id.as_deref())?)
}

pub(crate) fn checkpoint_review(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Review = parse(call.params)?;
    let (now, ids) = (ctx.now(), ctx.ids);
    let today = day::current(&ctx.config.load()?, now)?;
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        let reviewed = checkpoints::review(tx, p.review.clone(), now, today, ids)?;
        Ok(Changed {
            checkpoint_reviews: vec![reviewed.review],
            ..changed(reviewed.written)
        })
    })
}

pub(crate) fn checkpoint_edit(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: ReviewEdit = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            checkpoint_reviews: vec![checkpoints::edit(
                tx,
                &p.id,
                p.changes.clone(),
                p.expected_version,
                now,
            )?],
            ..Changed::default()
        })
    })
}

pub(crate) fn checkpoint_remove(call: Call<'_>, ctx: &mut Context<'_>) -> Result<Value, RpcError> {
    let p: Remove = parse(call.params)?;
    let now = ctx.now();
    mutate(ctx.store, call.method, &p.op_id, |tx| {
        Ok(Changed {
            deleted: vec![checkpoints::remove(tx, &p.id, p.expected_version, now)?],
            ..Changed::default()
        })
    })
}
