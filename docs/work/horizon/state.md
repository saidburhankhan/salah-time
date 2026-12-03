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

Review B is done: `docs/work/horizon/review.md` (ced129e), 19 findings. The user approved fixing
ALL of them plus a layering cleanup ("wrong code architecture cost us a lot"). Start after the
5h reset. Keep the 98% stop rule and the START.md token budget rules. One phase per commit, with
./scripts/test and clippy green after each:
1. docs/architecture.md with the layering rules:
   - domain: pure scoring/states/buckets/matching;
   - store: persistence only;
   - core: use cases;
   - protocol/CLI: thin;
   - QML and widget: display only.
   Then one server-side bucket/state source; delete the QML copies (HorizonReportView 314-372 and
   its range maths).
2. Tests: week/month goals ending mid-period, DST/timezone, the other listed gaps, and Today = Reports.
3. Upgrade safety: the pre-upgrade snapshot is never pruned; the FK check is scoped to the step;
   a DB guard for one goal per rule (migration 013).
4. Cleanup: one session matcher; drop report.week/month/block/horizon (move the CLI to the new reads);
   a single Counts text; protocol doc exact (incl. series future days); dead code removed.
5. Split QML files over 400 lines; no behaviour change.
Phase 1 DONE (d8ce449, then 1b). Gaps for phase 4: goals.history rows lack counts_text;
report.series `days` lists running days only (Days strip lost the dimmed non-running days). Also fix the nested goal form's double accent.
Before the install: backup to ~/salah-backups/<date>-pre-arch-cleanup/; check user_version,
sessions (166+), horizons and goals unchanged; before/after shots. Report per phase (commit, test
counts, lines removed) to the planning session. Never merge to main.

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

## Cleanup phase log (the planning session is offline; reports go here)

- Phase 1a d8ce449: domain range.rs (range resolve with prev/next, buckets with labels and partial
  marks, per-bucket goal states), counts_text; report.series range/show_by/goal_buckets. 340 Rust
  tests; 34 files, +550/−219.
- Phase 1b 74069d2: QML drops its range/bucket/state maths and renders server data; one Counts
  text from the server in app and widget; nested form has one accent button. ./scripts/test green
  (app 108, plugin 12); 20 files, +397/−714; HorizonReportView 1052 → 850 lines.
- Phase 2 running: 2a mid-period ends + DST/timezone + QML 86400000 sites; 2b medium test gaps.
- Phase 2 done (see the commit after b4f6812): 16 tests (356 total, 0 ignored). The goal-end rule
  moved to domain (Period::end_with). Bug fixed: horizon.remove left its reviews. Known limit: one
  UTC offset per day, so by_hour on DST change days is an hour off for pre-switch sessions (pinned).
  Lead decision for phase 4: a fixed horizon past its last day (before its final review) stops
  counting goals after day L; Day N shows "final review due" instead of colouring days red.
- Phase 3 running: upgrade safety.
- Phase 3 done: migration 013 (scope_key + unique goals_one_per_rule, tier/decision/name
  checks), one never-self-pruned pre-upgrade snapshot per run, step-local FK check. 360 tests.
  Live copy v12→v13: 173 sessions, 4 goals and 4 horizons unchanged, no goal ended.
- Phase 4 running: 4a one session matcher; 4d app-side cleanup (in parallel).
- Phase 4a 8a7b0ad: one session matcher (Scope::counts in domain; SQL only pre-filters; a test
  pins them together); in_all_work has one meaning. 362 tests.
- Phase 4b b4f8ae4: report.week/month/block/horizon removed; the CLI reports run on
  report.series/day/horizons. +472/−2466.
- Phase 4c running (doc = code test, goals.history counts_text, days running:false, fixed
  horizon stops counting after L with final_review_due, horizon.reorder, dead domain code, stale
  docs); 4d (app cleanup) running.
- Phase 4c (see the commit after c10c54e): protocol_doc test (doc = code), goals.history
  counts_text, days[].running, final_review_due (fixed horizon stops colouring after Day L;
  week/month goal periods past L still score), horizon.reorder, GoalView.progress_fraction,
  dead domain code, stale docs. 367 tests.
- Phase 4d ff68236: the server judges tiers; one state palette per side; dead app code removed.
  +173/−275.
- Next: 4e. The app/widget switch to horizon.reorder, progress_fraction, final_review_due and
  days[].running. Then phase 5 (QML splits), then install.
- Phase 4e 10d297c: the app and widget use horizon.reorder, progress_fraction,
  final_review_due, days.running and history counts_text. ./scripts/test exit 0. PHASE 4 DONE.
- Phase 5 started 2026-12-04 02:20 after the reset: 5a widget files and 5b app group 1 (report view, Main, Review, Checkpoint, HorizonDetail, GoalRow) are running; 5c (FilterBar, ProjectsSettings, EntryForm, SessionPrompt, GeneralTable, EntryFields) comes after 5b.
  phase 5, split the QML files over 400 lines with no behaviour change. Use 2–3 narrow Sonnet
  workers by file group: (a) BarWidget.qml + plugin; (b) HorizonReportView, Main, ReviewPage;
  (c) FilterBar, CheckpointPage, ProjectsSettings, EntryForm. Split points are in review.md
  appendix R3. Then install (backup, checks, shots, journal).
- Phase 5 done: 5a ee93543 (widget: BarWidget 1693→396), 5b 479d3d0, 5c 7908022 (every app
  QML under 400 except Main.qml at 416, which is mostly thin win.* wrappers).
- INSTALLED 2026-12-04 03:02: schema v13, 173 sessions, integrity ok, FK check empty; horizons,
  goals and tiers byte-identical to the backup; the widget hot-reloaded with no QML errors.
  Backup: ~/salah-backups/2026-12-04-pre-arch-cleanup/ (db, config, previous plugin copy,
  before-state dumps). After shots: scratchpad/after-arch/ (no regressions vs shots-r14).
  The open salah-app (started 21:09) runs the old build: reopen it.
  The stray scratch `salah serve` pid 2208464 (from 2026-12-03 07:24) is still running.
- ALL 19 review findings and the layering cleanup are done. Next: the user's live check; merge
  `horizon` to `main` only when the user says so.
