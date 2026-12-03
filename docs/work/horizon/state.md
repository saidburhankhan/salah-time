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

Items 10–14 are INSTALLED (2026-12-03): 523c377, 35e1282, ebaef2b, 8445183; schema
v12, 166 sessions. Backup: ~/salah-backups/2026-12-03-pre-horizon-projects/. The test
horizon "Horizon" (and its ended goal) was removed via `salah horizon remove`; "Quan"
was already gone; only "Quran" remains. Known: report.series returns floor/target for
days after today, but protocol-v1 says null (docs drift; for review B).

Queued after the item 14 install is reported (user request, 2026-12-03):
A. DONE: delegation rules in docs/START.md "Delegating to workers", applied from then on:
   one narrow slice per worker with named files; mechanical work on Sonnet; a step cap
   of ~150 (stop, stash or commit, report, fresh worker continues); briefs carry the
   needed facts; the lead checks each diff and test result before reporting.
B. Read-only architecture review of `horizon` vs `main`. Look for:
   - leftovers from removed models (attachments v1, excused days, Goals page, bars);
   - duplicated scoring/tier/bucket logic across core, protocol and app;
   - consistency of migrations 008–012, and whether fresh install = upgrade;
   - protocol drift from docs/protocol-v1.md;
   - oversized QML files;
   - test gaps.
   Findings ranked by severity in docs/work/horizon/review.md. No code changes; the
   user picks the fixes.
C. Merge `horizon` to `main` only when the user says so.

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
