# State: horizon

## Repository

- Branch: `horizon`. Commits: e271dd4 docs, ddf531b 1.1a, a61588e 1.1b, 4437814 app/widget
  on the v8 goal contract, 8c72441 1.2–1.3, db616df 1.4.
- Dirty: `docs/work/horizon/` only. Not installed; live DB still v7.

## Now

All planned stages are built, committed on `horizon` and installed live
(2026-12-03): Phase 1 backend (1.0–1.5) and Phase 2 app/widget (2.1 daily UI, 2.2/2.4
Reports page + weekly review states + checkpoint review page; 2.3 excused UI came with
2.1; 2.5 nothing to remove per the user's "keep existing features").
A read-only branch review found no blockers; its three bugs are fixed in 42f030a
(excused scaling only for summed measures; length edits rejected at/below a decided
checkpoint and one due rule everywhere; a final checkpoint closes the span on goal
day L). Polish 7d74bd0 (years on far dates, `salah open --page reports|checkpoint`).

Live data: schema v8, no horizon set up yet (status.horizon null). Backups:
`~/salah-backups/2026-12-03-pre-horizon/` (v7 `salah.db`, `config/`, `cache/`,
`salah-v8-before-2.2.db`, `salah-v8-before-fixes.db`) and the runner's
`~/.local/share/salah/salah.db.bak-v7-1796241717601185596`.

## Next

1. User: set up the horizon (Settings → Horizon, start 2027-01-01), join projects
   (project editor → Horizon) and add tiered goals; live check of bar, widget popup,
   Today card, calendar, Reports and Checkpoint pages. `omarchy restart shell` if the
   bar label does not show "D N" (hot reload covered it, but a restart is the sure path).
2. Fix only observed failures; then merge `horizon` into `main` and archive this item.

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
