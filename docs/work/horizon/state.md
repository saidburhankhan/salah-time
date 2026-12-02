# State: horizon

## Repository

- Branch: `main`
- Dirty files: `docs/work/horizon/` (plan, state, data-model), `docs/START.md`

## Now

Stage 1.0 done: `data-model.md` defines migration 008 (v7 → v8): stored session
assignment with a settle buffer (columns exist; backfill + reads switch),
`projects.in_all_work`, `items.outcome_test`, `horizons`, `horizon_projects`,
`goals` + `goal_tiers`, `excused_days`, `checkpoint_reviews` + `checkpoint_decisions`.
Decisions recorded 2026-12-02 in `plan.md` § Decisions: start 2027-01-01, all-work
exclusion list, `settle_days` default 7 (assignment only), outcome-test flag on tasks.
No code changed.

Current behaviour (v7): goals have one `target`, periods `day`/`week`, `at_most` only on
metric goals, `met` only; the streak is counted in
`app/src/qml/goals/GoalHistory.qml`. Reads resolve task sessions through the task's
current project/epic (`ASSIGNED_SESSIONS` in `crates/salah-store/src/reports.rs`,
`sample_query` in `crates/salah-store/src/goals.rs`). Live DB: 2 goals, removed/ended.
README claims tag-scoped goals, which the code does not support.

## Next

Stage 1.1: migration 008 per `data-model.md`, then domain/core/protocol/CLI for the
link (settle buffer), horizon, membership and redesigned day goals.

## Interfaces

- Goal shapes in the protocol change; app, widget, fixtures and `docs/protocol-v1.md`
  change in the same stage.
- New config field `settle_days` (config.json and `config_history`).

## Risks and blockers

- Switching reads to stored assignment changes `stats_epic_reassigned.json` semantics.
- Removal candidates wait for stage 1.5.

## Verification

- Partial unique indexes (`horizons_active`, `goals_one_per_rule`) checked in sqlite3:
  a second active row is rejected.
- Checkpoint dates for 2027-01-01 computed with `date -d`.
