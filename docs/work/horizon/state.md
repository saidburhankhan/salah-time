# State: horizon

## Repository

- Branch: `horizon`. Commits: e271dd4 docs, ddf531b 1.1a, a61588e 1.1b, 4437814 app/widget
  on the v8 goal contract, 8c72441 1.2–1.3, db616df 1.4.
- Dirty: `docs/work/horizon/` only. Not installed; live DB still v7.

## Now

**Correction 2026-12-03 (user): horizons are MANY**, created like projects (name,
start, length or open, outcome, attached projects, each with its own Day N,
checkpoints, reports and review). See `multi-horizon-fix.md`. The installed build
(b582502) has one global horizon and is superseded; live DB is v8 with no horizon rows.

In progress: backend worker — docs (plan/data-model/protocol), migration 009, core,
protocol, CLI, fixtures. Lead decisions in its brief: `status.horizons` list + nearest
`next_checkpoint`; one review per horizon checkpoint; final `renew` creates a successor
horizon from the day after L, `end` closes the horizon at L; day colour/streak over the
union of attached projects; `report.block/horizon` take `horizon_id`.

## Next

1. Integrate backend; then app/widget worker (Settings → Horizons list, project editor
   picks horizons, Reports/Checkpoint horizon selector, bar Day N of the first horizon
   + nearest checkpoint).
2. Full checks, backup live DB, install, journal check. Do not merge to `main`.

## Interfaces

- Goal shapes in the protocol change; app, widget, fixtures and `docs/protocol-v1.md`
  change in the same stage.
- New config field `settle_days` (config.json and `config_history`).

## Risks and blockers

- Switching reads to stored assignment changes `stats_epic_reassigned.json` semantics.
- Removal candidates wait for stage 1.5.

## Verification

- 42f030a: `./scripts/test` exit 0 ("All Salah tests passed": cargo, plugin JS, app
  tests incl. socket tests), `cargo clippy --offline --all-targets -- -D warnings`
  clean, `git diff --check` clean.
- Install: `./scripts/install`, `omarchy plugin validate` exit 0, `salah.service`
  restarted, `salah status --json` ok, `journalctl --user` shows no Salah/QML warnings
  after the hot reload.
- Offscreen screenshots of every new screen against a seeded scratch instance were
  reviewed (scratchpad `shots/`, `shots22/`).
