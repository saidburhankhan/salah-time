# State: horizon

## Repository

- Branch: `horizon`. Commits: e271dd4 docs, ddf531b 1.1a, a61588e 1.1b, 4437814 app/widget
  on the v8 goal contract, 8c72441 1.2–1.3, db616df 1.4.
- Dirty: `docs/work/horizon/` only. Not installed; live DB still v7.

## Now

Phase 1 backend stages 1.0–1.4 done and usable from the CLI: v8 schema (goals with
tiers/states, month period, stored assignment + `settle_days`, `in_all_work`,
`outcome_test`), horizon clock + membership with per-goal length and computed
checkpoints, day colour, streak, `status.horizon`, `report.day|week|month|block|horizon`
(minutes built on `stats.table`; equality tests), excused days, checkpoint review
(`checkpoint.pending|review|reviews`). App/widget adapted to the goal contract only
(states, tiers, month, settle days, counts-as-work, outcome-test toggles); no horizon UI.

Worker decisions worth knowing: one decision per goal per review (deciding checkpoint c
passes earlier undecided ones); closing a span sets `left_on` = yesterday; routine day
colour uses the routine's project as of day + settle_days; `report.*` use two snapshots.

## Next

1. Stage 1.5 done (6403b65): README only; Quality, Statistics Notes tab and Insights
   stay (user: keep existing app/widget features; goal UI may change per plan).
2. Phase 2.1 (app/widget daily: bar Day N + colour, Today colour/streak, calendar
   colours, project join form), then 2.2–2.4 report pages and checkpoint review page.
3. Before install: migration runs on the live DB (backup kept); live check per AGENTS.

## Interfaces

- Goal shapes in the protocol change; app, widget, fixtures and `docs/protocol-v1.md`
  change in the same stage.
- New config field `settle_days` (config.json and `config_history`).

## Risks and blockers

- Switching reads to stored assignment changes `stats_epic_reassigned.json` semantics.
- Removal candidates wait for stage 1.5.

## Verification

- db616df: `./scripts/test` exit 0 ("All Salah tests passed", includes app tests and
  plugin JS), `cargo clippy --offline --all-targets -- -D warnings` clean,
  `git diff --check` clean.
- Migration 008 checked on a live-DB copy by the 1.1a worker: stats.table and review
  figures equal the v7 binary's (3540 min).
- Checkpoint acceptance dates covered by domain tests.
