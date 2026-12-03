# Review: `horizon` vs `main` (2026-12-03)

Read-only architecture review before any merge. Three reviewers: migrations (R1), leftovers and
duplicated logic (R2), protocol, QML size and tests (R3). No code was changed. The user picks the
fixes; the details per finding are in the appendices below.

## Ranked findings

### High
1. **The app recomputes goal states for report charts** (R2): `app/src/qml/reports/HorizonReportView.qml:314-372`
   (`trendRows`, `bucketGoal`) sums goal periods per bucket and picks red/yellow/green itself. It never gives
   "over", drops the yellow band for at_most goals, and counts paused or empty periods as 0, so charts can
   disagree with `Tier::state` and with Today. Fix: `report.series` returns per-bucket goal rows with their
   state; the QML only draws.
2. **No test for week or month goals ending mid-period** when the horizon ends or `ended_on` is edited (R3);
   `horizon_clock.rs` covers day goals only.
3. **No DST or non-fixed timezone test** (R3): every test uses +05:00, `by_hour` and series use per-day offsets,
   and the QML date maths assumes 86400000 ms days.

### Medium
4. **A multi-step upgrade prunes the pre-upgrade snapshot** (R1): `backup.rs` `KEEP=3` takes a snapshot per
   step, so after v7→v12 only the v9–v11 snapshots remain. Fix: one snapshot per upgrade run, never pruned.
5. **Whole-DB `foreign_key_check` in migrations** (`migrations.rs:244-263`) (R1): any old orphan row blocks
   steps 8–12 and the app won't open. Fix: compare violations before and after each step.
6. **One-active-goal-per-rule has no DB guard** since 010 dropped `goals_one_per_rule` (R1): only the
   check-then-write in `goals.rs:313`.
7. **Two session-matching implementations** in the core (R2): SQL in `salah-store/src/goals.rs:71-152` and a
   Rust copy in `reports/series.rs:209-278`. Fix: one source.
8. **Old reads `report.week/month/block/horizon`** (~700 lines) are kept only for the CLI, and their week-colour
   rule differs from `report.series` (R2). Fix: move the CLI onto `report.series` and delete them.
9. **Range and block maths repeated in QML** (`HorizonReportView.qml:134-202`) instead of the core's
   `block_bounds` / `effective_block_days` (R2).
10. **"Counts" text in 4 versions** (GoalText.js, ReportText.js, widget GoalLogic.js, CLI) with diverging
    empty-Counts wording; **tier checks in 3 places**, and `backend_goals.cpp:17` silently drops a
    non-numeric floor or ceiling (R2).
11. **Protocol doc drift** (R3): `report.series` floor/target for future periods (doc says null; the code is
    intended), `changed.reviews` undocumented, scope `horizon` vs key `horizons`.
12. **Oversized QML** (R3): 17 files over 400 lines; `BarWidget.qml` 1692, `HorizonReportView.qml` 1052,
    `Main.qml` 802. Split points are in appendix R3.
13. **Test gaps, medium** (R3):
    - open-ended horizon renew and reports;
    - an empty horizon across all reads;
    - archived projects in lists or Counts;
    - checkpoint decision error paths and adjust-from-current-period;
    - the renew/remove cascade;
    - `report.series` rejections, a range after today, and the week-colour tie;
    - streak across horizon end, gaps and renewals.

    No unit tests in core `horizon.rs`, `checkpoints.rs` or `reports/{series,periods}.rs`.

### Low
14. **DB CHECKs weaker than the domain** (R1): a floor on an at_most tier; decision tier ordering; whitespace-only
    horizon names. Also 010 adds excludes for soft-deleted projects, the 012 back-fill keeps archived
    explicit includes, and some FK and `starts_on` indexes are missing.
15. **`projects.in_all_work` duplicates the `goal_scope` excludes** (R1): two sources of truth.
16. **Dead code** (R2):
    - `reports/GoalLine.qml` and its qrc line;
    - GoalText `tint`, `countedProjects`, `anyAllWork`, and ReportText `change`, `countsText`;
    - the JS fallbacks to the old single-scope shape;
    - `kReportKinds` for "day" only;
    - `goal_day` used only by a test, the goal `Kind` enum living in `horizon.rs`, and a `joined_on` test name.
17. **Stale wording** (R2): "bar" in comments, `protocol-v1.md:596`, `plan.md`, `data-model.md:416`; START.md says v11.
18. **Small app issues** (R2): `moveHorizon` sends N separate edits that can fail halfway; state colours are
    defined 4 times; range limits are hard-coded on both sides; app and widget fill progress differently.
19. **Others**: the C++ horizon tests are 500–650-line functions; a fresh install leaves backups of an empty DB;
    the nested goal form shows two accent buttons.

**Fresh install vs upgrade (R1):** a fresh v12 DB and the v7 backup upgraded to v12 have identical
`sqlite_schema` (86 objects), with ok integrity and FK checks. This is weak evidence, since the fresh path runs
the same steps. Re-runs and partial failures are safe: each step is one transaction.

## Suggested fix order
1. Items 1, 7, 8, 9: one server-side bucket and state source; QML draws only.
2. Items 2, 3, 13: tests.
3. Items 4, 5, 6: upgrade safety.
4. Items 10, 11, 16, 17: cleanup.
5. Item 12: splitting large QML files.


---

## Appendix R1

### Review: migrations 008-012 (read-only; branch horizon)

## Task 1 results
- Fresh DB (v0 -> v12) vs v7 backup upgraded (v7 -> v12): sqlite_schema (type,name,tbl_name,sql), whitespace-normalised: 86 objects each, ZERO differences (tables, columns, defaults, CHECKs, indexes, FKs identical).
- Both: user_version=12, foreign_key_check empty, integrity_check ok.
- Also upgraded copies of salah-v8-before-2.2.db and salah-v8-before-fixes.db: v12, fk clean, integrity ok.
- Caveat: "fresh" is built by running the same 12 steps, so equality only proves the data path does not alter schema. There is no independent canonical v12 DDL.
- Scratch dirs: $S/{fresh,up,salah-v8-before-2.2,salah-v8-before-fixes}. cargo test -p salah-store: 41 pass.

## Findings

### 1. [medium] Multi-step upgrade prunes the pre-upgrade snapshot
crates/salah-store/src/migrations/backup.rs:14 (KEEP=3), :115; called per step from migrations.rs:203.
Upgrading v7 -> v12 takes one snapshot per step (v7..v11) and each keeps only the newest 3. Observed after the upgrade: only bak-v9, bak-v10, bak-v11 remain. The v7 snapshot (the real pre-horizon DB, before the destructive 008 session rewrite and the 009 excused_days drop) and the v8 snapshot are deleted. The comment in 009 says "The migration backup keeps the old rows", which is false after a multi-step upgrade.
Fix: take one snapshot per run (before the first step) and exempt it from pruning, or prune only after the whole chain succeeds with KEEP applied per upgrade run; or name/keep a `pre-vN-to-vM` snapshot.

### 2. [medium] foreign_key_check blocks migration on any pre-existing FK violation
migrations.rs:244-263. The check is database-wide, not limited to tables the step touched. An orphan row in any old table (e.g. stale sessions/items reference from earlier versions, which ran with FK off in step 4) makes steps 8-12 fail with "violates a foreign key", and the app cannot open. Rolled back safely, but the user is stuck.
Fix: compare violation counts before vs after the step, or restrict to tables rebuilt by that step; at least report all offenders.

### 3. [medium] One-active-goal-per-rule is no longer enforced by the DB
010_goal_scopes.sql:~40 (goals_one_per_rule dropped with `DROP TABLE goals`), 008 created it in migrations.rs:82. Now only core (salah-store/src/goals.rs:313 goal_rule_taken) checks it, read-then-write. Daemon and CLI direct-open can race, and the check compares scope sets in Rust only. Acceptable if single-writer is guaranteed; otherwise duplicates are possible. Migration 008's END_REJECTED_V7_GOALS and index creation (migrations.rs:72-85) is therefore dead protection after v10. Fix: document, or add a canonical scope-hash column plus unique index.

### 4. [low] DB CHECKs weaker than domain validation
- goal_tiers (008/009 SQL :~120): floor allowed for at_most goals; domain (goal.rs:219) rejects it. DB cannot know direction, so a trigger or a note is the only option.
- checkpoint_decisions (011_goals_in_horizons.sql step 5): no `floor <= target` or `ceiling >= target` checks, while goal_tiers has both (domain Tier::validate enforces them for adjust tiers).
- checkpoint_reviews (009): renew_length_days is allowed with horizon_decision NULL/'end'; no CHECK tying them.
- horizons.name only length-checked (1..80); core trims via label(), DB would accept whitespace-only.
- horizons: checkpoint_every <= MAX and length bounds match domain (7..36500, 1..36500, block 7..365, outcome 200, note 5000). OK.
Fix: add the two CHECKs on checkpoint_decisions and renew_length_days in a new migration (v13) or accept.

### 5. [low] 010 creates exclude rows for soft-deleted projects
010_goal_scopes.sql:~30. `JOIN projects p ON p.in_all_work = 0` has no `p.deleted_at IS NULL` filter, whereas runtime (salah-store/src/goals.rs:391) filters deleted. Harmless to values (a deleted project has no new time) but pollutes scope sets, so core's "same scope set" comparison (goal_rule_taken) may differ for migrated vs new goals. Fix: add the filter (only matters for not-yet-migrated DBs).

### 6. [low] 012 back-fill inconsistency for archived projects
migrations.rs:110. All-work goals skip archived (paused) projects, but include entries bring their project even when archived. So an archived project can appear in the horizon list only via explicit include. Probably intended; document it.

### 7. [low] Fresh install leaves backup noise
Fresh DB at v0 runs all steps; snapshots are taken for v>0 steps, so a new install ends with bak-v9/v10/v11 files of an empty DB (observed). Also these can prune genuine older backups on a first-run of an existing-but-empty... Fix: skip snapshots when the DB has no user data (e.g. user_version 0 at start) .

### 8. [low] Indexes
- goals_active (ends_on, deleted_at): the common query `deleted_at IS NULL AND starts_on<=?` (goals.rs:256/264) cannot use it; goals_by_horizon (horizon_id, position) serves horizon_goals. Tables are tiny; fine.
- No index on checkpoint_decisions(goal_id), checkpoint_reviews(focus_project_id), goal_scope(project_id/epic_id/item_id): used only in joins by goal_id/review_id (covered by PK/unique). OK at this scale.
- horizons: no index on (deleted_at, position); list is tiny.
- horizons_active (single open horizon) removed in 009 deliberately; no leftover.

### 9. [info] FK actions
All FKs are NO ACTION except checkpoint_decisions.review_id ON DELETE CASCADE. Code never hard-deletes goals, horizons, reviews, projects (soft delete), so no dangling risk. Hard DELETEs only on horizon_projects (store/horizon.rs:239), goal_scope rows (goals.rs:568), checkpoint_decisions rewrite (horizon.rs:274). goal_tiers/goal_scope/horizon_projects have no cascade from goals/horizons, fine under soft-delete.

## Task 2 checklist
- Leftovers from removed models: none. excused_days (+ index) dropped in 009; checkpoint columns (outcome/length/checkpoint_every on spans, decisions.checkpoint, horizon_project_id) gone; goals_one_per_rule/goals_active replaced; horizon_projects v8 shape dropped in 011 and recreated in 012 with a new shape and same index name `horizon_projects_by_project` (dropped first in 011, so no clash). projects.in_all_work (added in 008) still read (stats.rs:303, goals.rs:391), so not dead, but it duplicates goal_scope excludes (two sources of truth).
- Temp tables: every TEMP table created is dropped in the same step (008: goal_chain/goal_live; 009: span_shape/review_*; 011: goal_project/goal_home); goal_tiers_new dropped in 009. Nothing leaks.
- Columns no code reads: grep found a reader or writer for every column of horizons, goals, goal_tiers, goal_scope, checkpoint_reviews, checkpoint_decisions and horizon_projects (store/horizon.rs, goals.rs, core). None unused.
- Re-run / partial failure: safe. Each step runs in BEGIN IMMEDIATE with the user_version bump and the Rust hooks (END_REJECTED_V7_GOALS, GOALS_ONE_PER_RULE, BACKFILL_HORIZON_PROJECTS) inside the same transaction; foreign_keys is toggled outside the tx (correct, PRAGMA is a no-op inside) and restored on error (migrations.rs:151-160); a failed step discards its snapshot; re-open on v12 is a no-op (verified by repeated runs). Test `failed_step_rolls_back...can_be_retried` passes. Concurrent migrators handled by the user_version re-check at :198.
- Only risk of a stuck DB is finding 2.
- 011 invents a horizon named 'Goals' with a random UUID-v4-shaped id (:~50); the 'Goals' lookup by name (ORDER BY position DESC) is unambiguous because the new row has MAX(position)+1. Fine.
- 008 step 1 rewrites sessions.project_id/epic_id for ALL task sessions to the item's current assignment (008_horizon.sql:7-13). Value-preserving versus the old read path, but it irreversibly freezes history; combined with finding 1 the only undo is the manual backup.

---

## Appendix R2

### Review 2: horizon branch, leftovers (A) and duplicated logic (B)

Read-only review of `horizon` vs `main`. Paths are relative to /home/saidburxon/rust/salah.
The greps for membership, attach, join, excused, GoalsPage, left_on, include_left and
joined_on come back clean in code (crates/, app/src, plugin/local.salah). The only hits
are unrelated (resource attachments, `attach_planner`) or sit in migrations and docs that
say the feature was removed. resources.qrc matches the qml/ tree on disk exactly. So
the leftovers are small, and the main risk is in Scope B.

## Scope B: duplicated logic (most important)

### B1. HIGH: the report page computes goal states itself, with different rules from the core
- app/src/qml/reports/HorizonReportView.qml:314-332 (`trendRows`) and :350-372 (`bucketGoal`).
- What: when a goal's periods are shorter than the chart bucket (a day goal on week or
  month buckets), or when a bucket is selected, QML adds up the period values, targets,
  floors and ceilings and works out red, yellow, green or over itself:
  - `trendRows` (:330): `value >= target ? green : value >= floor ? yellow : red`. It
    never gives `over` (ceiling ignored), and it adds paused or `none` periods as 0.
  - `bucketGoal` (:366): an `at_most` goal is green or red only. The core
    (`crates/salah-domain/src/goal.rs:245` `Tier::state`) gives yellow up to the ceiling.
  - It compares plain JS floats, while the core uses exact weighted comparisons
    (`goals.rs:72` `weighted_progress`). Metric goals are left out only in some branches.
- Why it matters: the same goal and days can be shown green in Today or the checkpoint
  review and red in the report's trend or selected bucket. Item 14 made these line
  charts the main view, so the mismatch is visible. Every change to the tier rules now
  has to be copied by hand into QML.
- Fix: have the core return per-goal rows for each bucket of `report.series` (value,
  summed floor, target and ceiling, and a state from `Tier::state` or a stated
  aggregate rule), or a `report.series` `goal_buckets` field. QML then only draws them.
  At the least, call one shared JS helper that copies `Tier::state` exactly, with
  over, the at_most yellow band, and paused or none periods kept out.

### B2. MEDIUM: the report page works out block, week and month ranges itself
- app/src/qml/reports/HorizonReportView.qml:71 (`blockDays`), :134-137 (`blockOf`),
  :139-147 (`currentAnchor`), :152-177 (`computeBounds`), :186-202 (`step`).
- What: the core already has `Horizon::block`, `effective_block_days` and `block_bounds`
  (crates/salah-domain/src/horizon.rs:55-64, crates/salah-core/src/reports/periods.rs:143)
  and Monday weeks (`Period::bounds`, crates/salah-domain/src/goal.rs:19). QML does the
  same maths again:
  - It falls back to `block_days || 100` when `effective_block_days` is missing.
  - It clips a block to `ends_on`, which the core `block_bounds` does not.
  - It uses `startDay || today` when there is no start day.
- Why it matters: if the block rule changes (for example how a short fixed horizon's
  block is sized), Block on the report page will quietly show a different range from
  the CLI, `report.block` and the checkpoint review.
- Fix: put the current block's `{k, from, to}` on HorizonView or the `report.series`
  result, or let `report.series` take `block: k`. Keep only plain date stepping in QML.

### B3. MEDIUM: session scope matching is written twice in the core (SQL and Rust)
- crates/salah-store/src/goals.rs:71-103 (`matches`) and :105-152 (`sample_query`),
  against crates/salah-core/src/reports/series.rs:209-257 (`hits`, `in_scope`) and
  :262-278 (`counted`).
- What: goal progress counts sessions with SQL. `report.series` and `report.day`
  count minutes with a Rust copy of the same rules: include, exclude, `none`, and
  "a removed epic matches nothing". The comment says "as the goal queries".
  The two read sessions from different places:
  - `tally` reads `store.report_sessions` (the stats scope).
  - `sample_query` reads `sessions` with its own filter: not deleted, and finished
    (`started_at IS NULL OR ended_at IS NOT NULL`).
- Why it matters: the minutes on a report line and its standard or state can disagree
  when a rule changes in one place (a new target kind, running sessions, deleted
  items). Nothing tests that the two give the same result.
- Fix: put the scope predicate in one place, either a domain
  `Scope::matches(&Session, live_epic)` that the SQL builder is tested against, or have
  `tally` run the store's scope SQL. Add a test that compares the goal value with the
  series minutes for the same scope and range.

### B4. MEDIUM: `report.week`, `report.month`, `report.block` and `report.horizon` are kept for the CLI only, with a second colour rule
- crates/salah-protocol/src/dispatcher.rs:81-84; handlers in
  crates/salah-protocol/src/horizon.rs:247-357; core crates/salah-core/src/reports.rs:396
  (`week`) and crates/salah-core/src/reports/periods.rs (all 357 lines);
  callers only crates/salah-cli/src/reports.rs:392-417. The docs say so
  (docs/protocol-v1.md:676-677).
- What: no app or widget client uses them (app tests even check they are never sent,
  app/tests/salah_app_tests.cpp:7481). `WeekReport` colours days across all horizons;
  `report.series` gives one horizon's week the colour of its worst week goal, else the
  most common day colour (series.rs:377 `period_colour`).
- Why it matters: about 700 lines of read code and fixtures are kept up to date for one
  CLI command, and `salah report week` can give a different week colour from the app's
  Week range for the same week.
- Fix: rewrite `salah report …` on top of `report.series` and `report.horizons`
  (and `report.day`), then remove the four methods. Or keep them and state the
  different colour rule in protocol-v1.md.

### B5. MEDIUM: the "Counts" text is written four ways
- app/src/qml/goals/GoalText.js:112 `scopeText` and :133 `countsText`;
  app/src/qml/reports/ReportText.js:24 `scopeCountsText`;
  plugin/local.salah/GoalLogic.js:46 `scopeLabel` and :79 `countsText`;
  the CLI's goal list text (docs/protocol-v1.md:426-428). The server also sends
  `scope_label` (crates/salah-domain/src/goal.rs:388).
- What: the empty-Counts text already differs: "nothing yet: choose its Counts",
  "Counts: nothing yet: choose its Counts", "nothing yet (choose its Counts)" and
  "Nothing (needs Counts)". The "except" and prefix rules are slightly different in
  each copy.
- Fix: have the core send the full text (`counts_text`, with `scope_label` extended
  to cover exclude and none). If the text must stay in the clients for translation,
  keep one JS helper per client.

### B6. MEDIUM: tier checks are in three places, and one silently drops a bad value
- app/src/backend_goals.cpp:17-24 (`bound`) and :28-40 (`writeTier`);
  app/src/backend_horizon_reports.cpp:22-31 (`tierBound`) and :50-64 (`decisionRows`);
  the core's `Tier::validate` (crates/salah-domain/src/goal.rs:211).
- What:
  - `bound` turns text that is not a number into "no bound", so a mistyped floor or
    ceiling is dropped without an error. `tierBound` reports it, and also accepts a
    "," decimal separator.
  - `writeTier` drops a floor for at_most. `decisionRows` sends it, and the server
    then rejects it.
- Fix: share one C++ tier parser, and trust the server's validation error (it already
  names the field). At the least, make `bound` report a bad number.

### B7. LOW: the progress-bar fill differs between app and widget
- app/src/qml/goals/GoalText.js:56 `ratio`: an at_most goal fills towards its ceiling.
  plugin/local.salah/GoalLogic.js:120-121: it always fills towards the target.
- Fix: one rule, ideally a `fraction` sent by the server in `Progress`.

### B8. LOW: client copies of server rules and constants
- `ReportText.stateShares` (app/src/qml/reports/ReportText.js:133) copies
  `Adherence::from` (crates/salah-core/src/reports/periods.rs:34) for each goal's
  StateCounts, rounding included. Better to send `adherence` on each goal of
  `checkpoint.pending`.
- HorizonDetail.qml:62-66 copies the checkpoint rule ("halfway and at the end" when
  length <= every) and the effective block. The server already returns `checkpoints`
  and `effective_block_days`.
- HorizonLogic.js:37 `horizonsOf` sorts by position again, although `status.horizons`
  is documented as already in position order.
- Range limits are hard-coded on both sides: 36600 (backend_horizon_reports.cpp:121
  against series.rs:111), 400 (backend_horizon.cpp:112 against reports.rs:442).
- Backend::moveHorizon (app/src/backend_horizon.cpp:270-300) works out the order
  (running first, then ended) in the client and sends N separate `horizon.edit` writes,
  so it can fail half-done. A `horizon.move` RPC would do it in one write.

### B9. LOW: the state colours are written four times
- GoalText.js:67 `stateTint`, ReportText.js:11 `dayTint`, GoalLogic.js:101 and
  HorizonLogic.js:11 `TINTS`, plus docs/design.md. The same hex values in each.
- Fix: in the app, have `ReportText.dayTint` call `GoalText.stateTint` (or move both
  into one Palette.js). In the widget, have HorizonLogic use GoalLogic's TINTS.

## Scope A: leftovers

### A1. LOW: GoalLine.qml is no longer used but still in resources
- app/src/qml/reports/GoalLine.qml (whole file); app/src/resources.qrc:21.
- Nothing creates `GoalLine`. GoalMeter and DayReportCard replaced it in item 14.
- Fix: delete the file and its qrc entry.

### A2. LOW: unused JS helpers
- GoalText.js:77 `tint`; :148 `countedProjects` (the v11 Counts prefill, replaced by
  `horizonProjectEntries` at :218); :174 `anyAllWork`.
- ReportText.js:99 `change` (the month all-work change, from the old Month report);
  :106 `countsText` (ColourCounts text, from the old week and month reports).
- Fix: delete them.

### A3. LOW: fallbacks for the single-scope goal shape that no longer exists
- GoalView always serializes `scope` (crates/salah-domain/src/goal.rs:391), yet these
  still fall back to `scope_label` or `project_id`/`epic_id`/`item_id`:
  - GoalText.js:127-130 and :153;
  - ReportText.js:43-46;
  - GoalLogic.js:65-77 and :85;
  - GoalsSection.qml:31-32;
  - GoalsSection.qml:23 "a row without scope lists falls back".
- Fix: remove the fallbacks, or mark them "CLI fallback only" if `goal list --json`
  output really lacks `scope`.

### A4. LOW: request machinery for report kinds that is no longer needed
- app/src/backend_horizon_reports.cpp:16 `kReportKinds{"day"}` and
  :83-104 `loadHorizonReports`/`loadHorizonReport(kind, …)`, plus `m_reportPeriods`
  and `m_reportRequests` keyed by kind. These came from day/week/month/block/horizon.
  Only "day" is left.
- Fix: replace them with `loadDayReport(day)` and a `dayReport` property, or leave
  them as they are.

### A5. LOW: domain leftovers from the attachment and goal-day model
- crates/salah-domain/src/horizon.rs:98-105: the goal `Kind` enum is in horizon.rs
  ("How a goal takes part in its horizon"; in v8 the kind belonged to the project
  attachment). Since v11 it is a goal field (goal.rs:314 `crate::horizon::Kind`).
  Move it to goal.rs.
- horizon.rs:107-110 `goal_day` is used only by a test (:367). `date_of` is
  documented as "goal day n". The test name `acceptance_dates_for_goals_joined_on_2027_01_01`
  (:354) refers to the removed join model.
- Fix: move `Kind`, drop `goal_day`, rename the test and the doc comments.

### A6. LOW: comments and docs that still describe bars (item 14 made them line charts)
- app/src/backend_horizon_reports.cpp:3 and :148 "selected bar"; app/src/backend.h:105-107;
  HorizonReportView.qml:108 "Bars for a range", :221 `selectBar`, :295 `barLabel`,
  :303 `barText`; ReportsPage.qml:57; crates/salah-core/src/reports/series.rs:115,
  :151, :321 ("bars", "One bar"); docs/protocol-v1.md:595-596 "Today draws them as
  bars" (DayReportCard.qml:143 is a LineChart); docs/work/horizon/plan.md:203-230
  (bars, clicking a bar).
- Fix: use "point", "bucket" or "period" in comments and docs. Renaming the functions
  is optional.

### A7. LOW: state and overview docs describe older stages
- docs/START.md:24 says "Items 1–9 … installed (v11)"; state.md says items 10-14 are
  installed at v12.
- docs/work/horizon/state.md:3-8: the "Repository" section is from stage 1 ("Not
  installed; live DB still v7").
- docs/work/horizon/data-model.md:416: the Reports row describes the old
  Day/Week/Month/Block/Horizon reports.
- data-model.md:311-320 describes the v8→v11 attachment migration. That is history
  and fine, but it should be marked as history.
- Fix: update the START.md row and state.md "Repository", and fix the data-model.md
  Reports row to "cards (`report.horizons`) and one horizon's series (`report.series`);
  Today: `report.day`".

### A8. INFO: checked and clean
- resources.qrc against disk: every qml/js file is listed, and there are no stale entries.
- Every other app QML component is used (checked by instantiation). DayColumnChart is
  used only by Statistics (ChartsView.qml:135), not by Reports or Today.
- Every `Q_PROPERTY` and `Q_INVOKABLE` for horizons, goals and reports is used by QML
  or C++.
- Widget i18n: all keys added on the branch are used. The unused `panel.countGoal`,
  `panel.time`, `panel.plus/minus*` and `session.for` keys date from before the branch.
- RPC: no `project.join`, membership, excuse or `horizon.set` handlers are left. They
  answer -32601, as documented (protocol-v1.md:182-188).
- CLI: no join, leave or excuse subcommands are left.
- Migrations 008-011 still create and then drop the removed tables. That is expected:
  the live DB is at v12, so they cannot be squashed.

---

## Appendix R3

### Review 3: protocol drift, oversized QML, test gaps (branch horizon, read-only)

Method note: static reading plus a script over the golden fixtures. I did not run the test suites. "No test found" means no test turned up by grep and by reading test names and bodies in the files named.

## 1. Protocol drift (docs/protocol-v1.md vs fixtures vs dispatcher.rs)

Overall the docs are close. Every dispatcher method is documented. The only method names the docs mention that the dispatcher lacks are the ones listed as gone: `horizon.set`, `day.excuse`, `day.unexcuse`, `history.get`, `project.join`, `project.leave`, `project.membership_edit`, `project.membership_remove`. They are documented as answering -32601, which is correct. My first diff flagged `review.save` as "code only", but that was a parsing artefact; the docs do cover it. No real method drift.

### F1 (medium) report.series: floor/target are non-null after today; the doc says null
- Doc: docs/protocol-v1.md:651-657. It says `floor` and `target` are "null with no such goal period read, so nothing after today's period", and `colour` is null after today.
- Code: crates/salah-core/src/reports/series.rs:321-372 (`lines()`). The first loop deliberately projects each goal period after today at the goal's current tiers over its live days.
- Fixture: crates/salah-cli/tests/fixtures/rpc/report_series.json. With today = 2031-05-14, periods 05-15 to 05-18 have `colour: null` but floor 55.0 and target 100.0.
- Why it matters: this is the known drift. The QML relies on the projection to draw the dashed standard line past today, and `HorizonReportView.qml:654` builds its `empty` flag from `p.target !== null`. A client written from the doc would misread the response.
- Fix: change the doc. State that floor/target are projected for future periods at current tiers, and only `colour` and `colours` are empty after today. Also add a test that asserts a future period's floor/target, so the behaviour is pinned. Today the fixture is the only pin.

### F2 (low) `changed.reviews` is returned but not in the doc's list of `changed` lists
- Doc: docs/protocol-v1.md:191-196. It lists items, sessions, projects, epics, resources, goals, horizons, checkpoint_reviews, tags, metrics, marks and deleted, and says "always carries every list".
- Code: crates/salah-protocol/src/methods.rs:393 has `reviews: Vec<Reflection>`. Fixtures (for example checkpoint_review.json) carry `changed.reviews`.
- Fix: add `reviews` (weekly `Reflection`) to the doc.

### F3 (low) The notification scope list and the `changed` key names do not line up
- Doc: docs/protocol-v1.md:1023-1024 uses the scope `horizon`. Mutation results use `changed.horizons`, and every other scope matches its key name.
- Code: crates/salah-protocol/src/message.rs:104-120 derives the names with `rename_all="lowercase"` and adds an explicit rename for `checkpoint_reviews`.
- The doc already says `horizon` (horizons), so this is only an inconsistency to note. Say so explicitly in "Evolution rules", because renaming the scope later would break subscribers.

### F4 (low) Fixture fields I checked that are documented
HorizonView fields (`effective_block_days`, `starts_in`, `goal_count`, `projects[].via_goal_ids`), GoalView `scope_label`/`scope.shared`/`scope.none`/`needs_counts`/`paused_project`, `CheckpointPending`/`PendingHorizon`, `ProjectRemoval`, `HorizonCard`, `Adherence` and `StateCounts` are all documented. Nullability matches, apart from F1.

Two things stay only partly pinned:
- `report.series` `sessions` is `[]` in the fixture, so `SeriesSession` is documented but never shown. The doc and the code could drift unseen. Add one fixture row.
- `day.json` has `horizon: null`, so `DaySummary` under `day.get` is not exercised by a fixture. It appears only via `report_day.json` and `status_horizon.json`.

## 2. Oversized QML (wc -l, over about 400 lines)

Ranking: BarWidget.qml 1692; HorizonReportView.qml 1052; Main.qml 802; FilterBar.qml 768; SalahClient.qml 744; ReviewPage.qml 695; ProjectsSettings.qml 651; EntryForm.qml 648; SessionPrompt.qml 592; CheckpointPage.qml 549; TimelineRow.qml 508; GeneralTable.qml 471; SessionPanel.qml 464; HorizonDetail.qml 453; EntryFields.qml 435; GoalRow.qml 421; QuickAdd.qml 405.
Below 400: TrendsChart 395, LineChart 376, ItemResources 371.

Line ranges are approximate, taken from top-level children and function groups.

### F5 (medium) plugin/local.salah/BarWidget.qml, 1692 lines
- 14-646: root state (about 25 properties and note/session panel state) plus about 50 functions. Split the transport and mutation handling into one object, for example `BarState.qml`, or a plain QtObject. In-file groups:
  - note editing, 365-425
  - session panel open/close, 427-490
  - mutation success/failure, 588-632
  - location sync, 516-529 and 633-645
  - prayer helpers, 270-295
- 678-760: SalahClient plus two Process blocks. Move them to a `SalahBackend.qml`.
- 880-1307: the `PanelKeyCatcher` content, about 430 lines. Its timeline model (`desiredRows`, `syncTimeline`, `reapplyPending`, 995-1181) and drag state (`beginDrag` ... `finishDrag`, 1187-1268) are logic. Extract a `TimelineController.qml`, or move the logic into the existing `DragLogic.js` and `CreationLogic.js`. They are already unit-tested as JS, so moving logic there is the cheapest fix.
- 1308-1692: the Flickable and its Column. Natural components:
  - header and prayer countdown, 1317-1390
  - reminders, 1332
  - the existing HorizonLine/GoalChips/RunningCard/SessionPanel/QuickAdd stay
  - timeline list, 1469-1546
  - footer, 1547-1692 (the weekly review prompt, then the Open app and Checkpoint buttons). Extract these as `PanelFooter.qml`.

### F6 (medium) app/src/qml/reports/HorizonReportView.qml, 1052 lines
- 49-350: about 25 date and range helpers (`parse`, `addDays`, `monday`, `computeBounds`, `step`, `granularity`, `showBy`...) and bucket maths (`bucketGoal`, `trendRows`, `periodGoal`, 275-386). Move these to `HorizonRange.js` or `ReportRange.js`. They are pure and can then be unit-tested outside the C++ harness. This is the biggest win here.
- 388-464: inline components `EmptyLine` and `SessionList`. Move them to their own files.
- 465-615: three header rows (range selector, stepper, custom range). Extract `ReportRangeBar.qml`.
- The `ReportSection` blocks are already independent. They sit at 623 sessions, 646 hours, 817 goals, 909 buckets or chips, 961 line chart, 1002 checkpoint track, 1021 tests, 1032 review history. Make each section its own component with a `view` property: `HoursSection` (646-816, about 170 lines), `GoalsSection` (817-908).

### F7 (low) app/src/qml/Main.qml, 802 lines
- Lines 81-111 hold the theme colours. Extract a `Theme.qml` singleton.
- Lines 160-506 are about 40 formatting and lookup helpers (`projectById`, `epicName`, `durationText`, `elapsedClock`, `scaleTint`, `valuesText`...). Move them to `Format.js` and `Lookup.js`.

### F8 (low) smaller files
- FilterBar.qml 768:
  - 17-120: choice computation. Extract it to JS or a `FilterModel.qml`.
  - 143-334: query/restore/set* functions.
  - 369-670: six filter rows, each an `RowLayout { RowTitle + Flow }` (tag, project, epic, task, metric, range). Extract a `FilterRow.qml`.
  - 671-768: the metric range popup. Extract it.
- ReviewPage.qml 695: 213-290 is `SectionTitle`/`Total`/`Totals`, already inline components. Move them out. 295-695 is the week body, which splits into totals, reflection editor and notes search.
- CheckpointPage.qml 549: 192-259 horizon summary, 285-400 per-goal decision `Repeater` delegate, about 115 lines. Extract `GoalDecisionRow.qml`, which would also be the testable unit for adjust tiers. 401-534 are the remaining `ReportSection`s.
- ProjectsSettings.qml 651: 145-258 is the editor `Popup`, which becomes `ProjectEditor.qml`. 258-363 is the list, 363-651 the card.
- EntryForm.qml 648: 354-404 repeat/weekday controls (`RepeatPicker.qml`); 104-221 attachments and metrics logic.
- SessionPrompt.qml 592: Flickable at 230 is the whole form. Notes (41-140) and metric rows are the split.
- SalahClient.qml 744: no UI. It is a transport and an RPC wrapper. Splitting is optional; group the per-domain calls.
- TimelineRow.qml 508: 271-364 and 364-486 are two big Column/Row blocks (title/metadata and actions).
- HorizonDetail.qml 453, GoalRow.qml 421, EntryFields.qml 435, GeneralTable 471, SessionPanel 464, QuickAdd 405: only just over the line and cohesive. Leave them for now.

## 3. Test gaps

What exists (tested): many horizons side by side, Day N and checkpoints, per-goal decisions with renew/end/replace, project add/remove with preview and needs_counts, report.series (minutes equal stats.table, day/week/month, long ranges), streak/day colour, settle_days.
- rpc/horizon_clock.rs: crud, status, not-yet-begun countdown, red breaks streak.
- rpc/horizon_review.rs: two horizons, renew, end, replace, edit/remove of reviews.
- rpc/horizon_projects.rs: one long test.
- rpc/horizon_series.rs: three tests, one of them open-ended over two years.
- salah-domain/src/horizon.rs: unit tests for checkpoints, colour, streak.
- app/tests/salah_app_tests.cpp: `horizonsHoldGoalsAndDailySurfaces`, `horizonReportsAndCheckpointReviewFollowFixtures`, `goalsLiveInHorizonsAndEditors`, `goalCountsAreChosenNeverSilentlyAllWork`, `settleDaysAndOutcomeTestReachTheProtocol`.
- plugin/local.salah/tests/horizon_logic_test.js: bar mark and summary only.

Structural gap: salah-core/src/horizon.rs (1051 lines), checkpoints.rs (703), reports/series.rs (622), reports/periods.rs (357) and salah-store/src/horizon.rs (331) have no `#[test]` or `cfg(test)` at all. The `lines()` function in series.rs is tested only through one RPC fixture. Everything leans on slow end-to-end tests whose failures are hard to localise.

### F9 (high) No test for a week or month goal ending mid-period via horizon end / ended_on
- Doc: docs/protocol-v1.md:520-522 says ending a horizon ends its goals "with the period containing it".
- Test: horizon_clock.rs:218-262 ends the horizon with a day goal only (ended_on 2031-05-14, `ends_on` equals that day). Week and month goals ending at the period's end, and the first period for a not-yet-begun goal, are untested. The same applies to `goal.end`, which in `ends_on_the_end_of_the_last_full_period` is only partly covered by goals.rs.
- Also untested: `horizon.edit` moving `ended_on` earlier or later, and reopen with a week goal. That changes what `report.series` and the checkpoint windows show (series.rs:311 reads `g.ends_on`, `h.ended_on`, `h.last_day()`).
- Fix: add one RPC test with day, week and month goals, ending on a Wednesday, a month-end and the first day of a period, and assert `ends_on`, `report.horizon` counts and `report.series` periods after the end.

### F10 (high) No test for DST or any non-fixed timezone
- All horizon and series tests use fixed offsets (`+05:00`, for example horizon_series.rs:19-84, 367). `by_hour` and day boundaries use `historical_clock(...).offset_seconds` per day (series.rs:461-470), which is written for a changing offset but never exercised.
- Untested:
  - a spring-forward day (23 hours) and a fall-back day (25 hours) for `by_hour`, tracking-day assignment of sessions near midnight or sleep end, and checkpoint dates;
  - a negative offset;
  - a user who changes location mid-horizon;
  - the QML side, which uses `86400000` ms arithmetic and `new Date(...)` (HorizonReportView.qml:92-100 `dayCount`, `addDays`). `Math.round` saves the 23/25-hour case, but nothing tests it.
- Fix: one RPC test with a historical clock whose offset changes on two days, and a QML/JS test for `dayCount` across a DST change. Pull those helpers into a JS module (see F6) so Node can test them.

### F11 (medium) Open-ended horizons: thin coverage
- Covered: creation (horizon_clock.rs:10-22, `add_horizon` with `None`), one long series read (horizon_series.rs:358-380), checkpoints in checkpoints.rs.
- Not found:
  - `checkpoint.review` with `renew_open` (renew keeps it open) or a renew from a fixed horizon to open (`renew_open`), asserted on the successor;
  - `horizon.edit` switching between fixed and open (`length_days: null`) with checkpoints recomputed and past reviews kept;
  - `report.block`/`report.horizon` for an open-ended horizon (`effective_block_days`, `next_checkpoint` never null, `final` never true);
  - `checkpoint.pending` after a long gap (many due checkpoints, `passed` list).
- Fix: add them to horizon_review.rs (renew) and horizon_clock.rs (edit).

### F12 (medium) Empty horizon (no goals, no projects) in reports and checkpoints
- Only `status.goal_count == 0` (horizon_clock.rs:333) and `horizon_list_empty.json` (no horizons at all) are asserted.
- Not found: `report.series`, `report.horizon`, `report.block`, `report.horizons`, `checkpoint.pending` and `checkpoint.review` for a horizon with no goals. The expectations are `colour: null`, `adherence.scored: 0`, `green_percent: null`, and no division by zero. Also the final-checkpoint `end`/`renew` of a goalless horizon, and `horizon.remove` of one.
- Fix: one test calling each report method against a goalless horizon.

### F13 (medium) Archived/removed projects in Counts and on the horizon list
- Doc: `HorizonView.projects` is "live projects only" (docs/protocol-v1.md:530-532); `goal.edit` "targets the goal already had may have been removed since" (:410-411).
- goal_scopes.rs:315-332 covers pausing and archiving for `paused`, but there is no test for:
  - a project archived while on a horizon list: does it vanish from `horizon.projects`, and can `horizon.project_remove` still target it (validation "not on the horizon")?
  - `horizon.project_add` of an archived project (rejected per doc, no test found);
  - a goal whose only included project is archived: `needs_counts`, `paused`, or both?
  - `project.edit` unarchive and the goal's recovery;
  - `renew` copying a project list that contains an archived project.
- Fix: extend horizon_projects.rs with an archive/unarchive sequence and assert `projects`, `goal.paused` and `needs_counts` at each step.

### F14 (medium) Checkpoint decisions: error paths and apply effects
- Covered: tier validation, `keep` with tiers rejected (horizon_review.rs:233), `adjust` with tiers applied in renew (:265), `adjust` note-only (:362), `end`, `replace` (:549).
- Not found:
  - an `adjust` that makes an `at_most` or metric goal invalid (floor above target, tier equal to zero);
  - `adjust` applied "from the current period" for week and month goals, with history keeping the old tier;
  - a decision on an ended goal (documented as error or `keep` only);
  - a duplicate goal and a goal of another horizon (the doc lists them, and `validation` and `not_found` are asserted for only some);
  - `checkpoint.edit` replacing decisions with tiers "recorded, not applied" (doc :110) asserted against the live goal;
  - `focus_project_id` carry-over, "the horizon's latest review's until the next";
  - a review that passes earlier unreviewed checkpoints (`passed`);
  - removing a review makes the checkpoint due again (doc :699-702).
- Fix: table-driven validation test in horizon_review.rs; QML/C++ test of the per-goal decision row (CheckpointPage.qml:285-400).

### F15 (medium) Renew/end/delete cascade
- Covered: `renew` creates the successor with 60 days and copies goals, an `end` decision, `horizon.remove` in horizon_clock.rs and horizon.rs.
- Not found:
  - `horizon.remove` on a horizon that has reviews, ended goals and a renewed successor: assert `changed.deleted` holds the goals and reviews, the sessions, projects and tasks stay, and the successor is untouched;
  - renew when the successor's start (`ended_on` + 1) falls mid-period, so goal copies start "on the first period start on or after Day 1" (doc :693-694), for week and month goals;
  - renew when the original already has an ended goal, or an all-work goal with an exclude list: is the copy exact?
  - `horizon.project_*` after renew: the successor's list is independent of the original;
  - removal of a horizon that is another's `renew` source.

### F16 (medium) report.series: ranges and buckets
- Covered: minutes equal `stats.table`, month and day intervals, long ranges (horizon_series.rs).
- Not found:
  - rejection tests for a reversed range, more than 36600 days, and an unknown interval (all three are listed in the doc at :106; I found no `bad(...)` test for them in horizon_series.rs);
  - a range starting before Day 1 or after `ended_on`, and a range entirely after today (`days: []`, `periods` with floor/target only, see F1);
  - a week or month bucket with a partial first or last bucket (the QML `partial()` is C++ tested, the Rust prorating of `lines()` for partial buckets is not);
  - a bucket mixing an `at_most` goal and a metric goal (both are skipped in `lines()`, so `floor`/`target` come out null only if nothing else exists);
  - `colour` choice for a week (worst state of week goals, else the most frequent scored day colour, "a tie takes the worse"): the tie rule has no test I could find.

### F17 (medium) Day colour / streak edge cases
- Covered: domain unit tests (`day_colour_is_the_worst_state_and_over_is_green_with_a_flag`, `red_breaks_the_streak_and_today_never_breaks_it`) and RPC `red_breaks_the_streak_and_today_never_breaks_it`, `day_colours_follow_horizon_goals_only...`.
- Not found: a streak crossing a horizon's end (ended mid-streak) or a gap between two horizons ("0 on a day no horizon runs"; "a day with colour null counts"); a streak that spans a renewal boundary; the metric `none` day and a routine's unscheduled day as neutral; a streak across a change of tracking-day config. Add them to the domain unit tests, which are cheap.

### F18 (low) settle_days assignment locking
- assignments.rs covers move inside and outside the buffer and `settle_days: 0` and rejection of 61. I did not find a test where a horizon-goal report changes after the move: that is, `report.series`/`report.day` for a horizon whose goal counts a project, with a task moved across projects inside the buffer, and a report read before and after the settle boundary passes. horizon_reports.rs:2 mentions "settled routine moves keeping their day colours" as one case only.

### F19 (low) Outcome tests
- Covered: horizon.rs `only_a_one_time_task_with_a_project_is_an_outcome_test`, `settleDaysAndOutcomeTestReachTheProtocol` (C++), periods.rs.
- Not found: `OutcomeTest` listing in `report.series.tests` for a range that cuts a block, the project removed from the horizon after the test ran, or a test whose session was edited or removed afterwards, and `previous_tests` in `checkpoint.pending`.

### F20 (low) Plugin and C++ test hygiene
- app/tests/salah_app_tests.cpp is 8658 lines. The horizon tests are very long single functions: `horizonReportsAndCheckpointReviewFollowFixtures` (7393-8046, about 650 lines), `horizonsHoldGoalsAndDailySurfaces` (6866-7393, about 530) and `goalsLiveInHorizonsAndEditors` (8257-8420). When one assertion fails, the rest of the function is hidden. Split by surface (Today, Reports, Horizons page, Checkpoint).
- Many tests QSKIP when `AF_UNIX` is unavailable in the sandbox (the FakeDaemon fixtures). Per the project memory, the lead must run them outside the sandbox.
- Plugin JS tests cover horizon bar marks and goal chips, but not the flows of `needs_counts` (only the "Counts:" label in goal_logic_test.js:176-186) or the checkpoint bar badge for `checkpoints_due` beyond line 133-141. There is no JS test for `HorizonDay`/Day N text on a horizon that ended.

## Suggested order
1. F1 doc fix plus a pinned future-period test (small, closes the known drift).
2. F9, F10, F12, F13 as new RPC tests (each is one test).
3. F6 and F5: extract the pure JS helpers first (also enables F10's JS test). The rest of the QML splits are optional.
