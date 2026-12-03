# State: horizon

## Repository

- Branch: `horizon`. Commits: e271dd4 docs, ddf531b 1.1a, a61588e 1.1b, 4437814 app/widget
  on the v8 goal contract, 8c72441 1.2–1.3, db616df 1.4.
- Dirty: `docs/work/horizon/` only. Not installed; live DB still v7.

## Now

Correction 2026-12-03 implemented and installed: MANY named horizons (own start,
length or open, checkpoint interval, outcome, Day N, checkpoints, Block/Horizon
reports and reviews), full CRUD for horizons, attachments and checkpoint reviews
(edits always allowed), excused days removed. Commits 4a3761d (backend, migration 009)
and 14a227e (app/widget: Horizons page, project-editor attachments, selectors on
Reports/Checkpoint, review edit/delete, no excuse UI).

Live (2026-12-03): schema v9, 160 sessions; the user's horizon from 2026-12-03 is now
"Horizon" (open-ended, Day 1); the 1 excused day was dropped (kept in backups).
Backups: `~/salah-backups/2026-12-03-pre-multi-horizon/` (v8 `salah.db`, `config/`)
and runner `~/.local/share/salah/salah.db.bak-v8-1796263392918800796`; earlier v7
backups in `~/salah-backups/2026-12-03-pre-horizon/`.

Known follow-up: `block_days` defaults to 100 even for short horizons (a 40-day
horizon's Block report becomes available only after it ends); consider defaulting
to min(100, length).

## Queue (2026-12-03, user additions via the planning session)

Running: goal include/exclude scopes backend (migration 010, fix item 7); Horizons card
view/edit mode (app). Then, in order: goal-scope app UI ("Counts"/"Except"); Reports
redesign (fix item 8: day report on Today under the calendar; Reports = horizon cards ->
per-horizon page with Week/Month/All charts; backend series where missing). Committed
not installed: 7728924 (block = length when shorter). Backup before each install.

## Next

1. User live check: Horizons page (sidebar), rename "Horizon", add others, attach
   projects; Reports/Checkpoint; widget popup lines. `omarchy restart shell` if the bar
   does not show Day N.
2. Fix observed failures; merge `horizon` to `main` only when the user says so.

## Interfaces

- Goal shapes in the protocol change; app, widget, fixtures and `docs/protocol-v1.md`
  change in the same stage.
- New config field `settle_days` (config.json and `config_history`).

## Risks and blockers

- Switching reads to stored assignment changes `stats_epic_reassigned.json` semantics.
- Removal candidates wait for stage 1.5.

## Verification

- 14a227e: `./scripts/test` exit 0 (cargo 307+, plugin JS, app tests incl. socket),
  clippy `-D warnings` clean, `git diff --check` clean.
- Install: plugin validate 0, service restarted, `salah status --json` shows
  `horizons` [Horizon, Day 1], journal: no Salah/QML warnings after the reload.
- Offscreen screenshots reviewed: scratchpad `shots-mh/`.
