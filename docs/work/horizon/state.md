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

## Now (2026-12-03, resumed on the personal account)

Model change approved by the user (fix item 9): a horizon CONTAINS its goals; project
attachment is removed. Order agreed with the planning session:
1. Backend worker (running): docs, migration 011 (goals.horizon_id NOT NULL, kind on
   goal, decisions per goal, drop horizon_projects), RPC/CLI, no "attach" wording.
2. App/widget: Horizons page = home of goals (reuse `git stash@{0}` "goal-scope app UI
   WIP": the Counts/Except form, unverified), remove attachment UI, Goals nav ->
   Horizons, Checkpoint per goal, Review by horizon, no "attach" wording anywhere.
3. Reports/Today redesign (item 8) on this model.
4. Full checks; back up the v9 live DB; one install runs 010 + 011; journal check.
Report each committed step to the planning session. Never merge to `main`.

Progress: step 1 committed 8954cc3 (backend, migration 011, 318 tests); step 2
committed (app/widget, Horizons = home of goals; ./scripts/test exit 0). Next: step 3
Reports/Today redesign (item 8), then step 4 install (backup v9 first). A stray scratch
`salah serve` (pid 2208464, XDG_RUNTIME_DIR=/tmp/hcrt.F4Fk) left by a worker: the user
should kill it. Paused at 97% of the 5h window.

Committed since the stop: 6150d90 goal include/exclude backend (migration 010; 315
tests pass). Not installed: 7728924, b5380df, 6150d90. Live = 14a227e, v9.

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
