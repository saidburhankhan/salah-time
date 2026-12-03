# State: horizon

## Repository

- Branch: `horizon`. Commits: e271dd4 docs, ddf531b 1.1a, a61588e 1.1b, 4437814 app/widget
  on the v8 goal contract, 8c72441 1.2–1.3, db616df 1.4.
- Dirty: `docs/work/horizon/` only. Not installed; live DB still v7.

## Now (2026-12-03 ~12:00)

All items of `multi-horizon-fix.md` (1–9) are built, committed on `horizon` and
INSTALLED live:
- many named horizons with their own length, checkpoints, reports and reviews; full
  CRUD (4a3761d, 14a227e, 7728924, b5380df);
- excused days removed (4a3761d);
- goal Counts/Except scope lists (6150d90, migration 010);
- a horizon contains its goals; no project attachment; per-goal checkpoint decisions
  (8954cc3 backend, migration 011; 76f9ed9 app);
- Reports/Today redesign: day report under the Today calendar; Reports = horizon cards
  -> per-horizon Week/Month/All page; new reads report.horizons, report.series (b2ad3f6).

Live: schema v11, 162 sessions, 2 goals both in "Horizon" (Day 1, open-ended).
Backups: `~/salah-backups/2026-12-03-pre-goals-in-horizons/` (v9 db + config), runner
`salah.db.bak-v9-…`, `bak-v10-…`; older ones in `2026-12-03-pre-multi-horizon/` and
`2026-12-03-pre-horizon/`.

To confirm with the user: report.series week colour = worst week-goal state, else the
most common day colour; floor/standard lines sum at_least minutes goals prorated by
overlapping days. A stray scratch `salah serve` (pid 2208464) may still run.

## Next

1. User live check (Horizons page = home of goals; Today day report; Reports cards and
   horizon page; Checkpoint per goal; widget). `omarchy restart shell` if the bar label
   is stale.
2. Fix observed failures; merge `horizon` to `main` only when the user says so.

## Interfaces

- Goal shapes in the protocol change; app, widget, fixtures and `docs/protocol-v1.md`
  change in the same stage.
- New config field `settle_days` (config.json and `config_history`).

## Risks and blockers

- Switching reads to stored assignment changes `stats_epic_reassigned.json` semantics.
- Removal candidates wait for stage 1.5.

## Verification

- b2ad3f6: `./scripts/test` exit 0 (cargo, plugin JS, app tests incl. socket),
  clippy `-D warnings` clean, `git diff --check` clean.
- Install 2026-12-03: plugin validate 0, salah.service restarted, `salah status --json`
  ok, user_version 11, journal: no Salah/QML warnings.
