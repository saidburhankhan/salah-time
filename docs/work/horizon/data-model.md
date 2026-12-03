# Data model: horizon

Stage 1.0. The final tables for the whole horizon work, written as one migration
`008_horizon.sql` (schema v7 → v8) in stage 1.1, so stages 1.2–1.5 add code only.
Conventions follow `001_schema.sql`: days `YYYY-MM-DD`, RFC 3339 UTC timestamps, synced
entities carry `created_at`, `updated_at`, `deleted_at`, `version`. The migration runner
keeps its usual backup (`salah.db.bak-v7-…`).

Live database on 2026-12-02: v7, 153 sessions (147 on tasks, 110 of those with a stored
project), 4 projects, 4 epics, 2 goals (one removed, one ended; none active), no
`replaces_id` chains.

## 1. Session assignment (history stays put)

**No new columns.** `sessions.project_id` and `sessions.epic_id` already exist; today
reads ignore them for task sessions (`ASSIGNED_SESSIONS` in
`crates/salah-store/src/reports.rs` joins the task's current project and epic).

Migration:

```sql
UPDATE sessions SET
  project_id = (SELECT i.project_id FROM items i WHERE i.id = sessions.item_id),
  epic_id    = (SELECT e.id FROM items i JOIN epics e
                ON e.id = i.epic_id AND e.deleted_at IS NULL
                WHERE i.id = sessions.item_id)
WHERE item_id IS NOT NULL;
```

The backfill uses the current assignment, so every report reads exactly what it reads
today on the day of the migration.

Rules from v8 on:

- Creating a session, or editing a session onto another task, stores that task's
  project and epic at that moment. A direct session stores what it was logged on.
- **Settle buffer** (decided 2026-12-02): config `settle_days`, default 7, editable in
  Settings (`0..=60`). Moving a task (project/epic changed or cleared) re-stamps its
  sessions whose `day` ≥ today − `settle_days`, in the same transaction; older sessions
  are settled and keep their assignment. Only the assignment settles: a settled
  session's time, values and note stay editable, and editing a settled session onto
  another task still stores that task's assignment (an explicit edit of that session).
- A task move therefore changes past days' colours only inside the buffer.
- `ASSIGNED_SESSIONS` reduces to `sessions` plus the task title. Every reader (stats,
  sessions, insights, reviews, goals, epic totals, epic removal check) therefore uses
  the stored assignment. A soft-deleted epic still reads as no epic.
- `docs/protocol-v1.md` §"All session filters and groups resolve project, epic … at read
  time" is replaced; `stats_epic_reassigned.json` changes meaning (past sessions stay).
- Tags are unchanged: a session's tags remain its task's current tags (non-goal).

Index: `sessions_by_project_day` and `sessions_by_epic_day` now serve task sessions too;
`sample_query`'s two-branch union becomes one indexed query per scope.

## 2. Horizons (many; corrected 2026-12-03, schema v9)

v8 had one global horizon (a shared clock) and put length and checkpoints on each
membership. The user's correction (`multi-horizon-fix.md`): horizons are many objects,
each with its own length, checkpoints, reports and review. Migration
`009_many_horizons.sql` (v8 → v9) rebuilds the tables below.

```sql
CREATE TABLE horizons (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),  -- not unique
    start_day        TEXT NOT NULL,                       -- its Day 1
    length_days      INTEGER CHECK (length_days IS NULL OR length_days BETWEEN 1 AND 36500),
                                                          -- NULL = open-ended
    checkpoint_every INTEGER NOT NULL DEFAULT 100 CHECK (checkpoint_every BETWEEN 7 AND 36500),
    block_days       INTEGER NOT NULL DEFAULT 100 CHECK (block_days BETWEEN 7 AND 365),
    outcome          TEXT CHECK (outcome IS NULL OR length(outcome) BETWEEN 1 AND 200),
    position         INTEGER NOT NULL,
    ended_on         TEXT,                                -- NULL = running or not begun
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT,
    version          INTEGER NOT NULL CHECK (version >= 1),
    CHECK (ended_on IS NULL OR ended_on >= start_day)
);
```

- **Several horizons run at once** ("Quran 1000", "Health", "Career season 100"); no
  one-active index. Each is listed in `position` order.
- Day N of day `d` = `d − start_day + 1`. Block k = Day N `block_days·(k−1)+1 ..
  block_days·k`; blocks feed that horizon's Block report. When a horizon is shorter than its block size, its Block report covers its whole length. (Effective
  block size = min(`block_days`, `length_days`), computed at read time.) A horizon may start in the
  future ("starts in N days").
- A horizon **runs** on `d` when `start_day ≤ d` and (`ended_on` is NULL or `d ≤
  ended_on`) and it is live.
- **Every field stays editable** (user, 2026-12-03): name, start, length or open,
  interval, block length, outcome, position, `ended_on`. Day N, blocks and checkpoints
  are recomputed. A goal's days count only while its horizon runs.
- `horizon.end` sets `ended_on` (default yesterday) and ends its goals that day (a week
  or month goal ends with the period containing it); reopening the horizon does not
  resurrect them. `horizon.remove` soft-deletes the horizon with its goals and
  checkpoint reviews; sessions, projects and tasks are never touched.

## 3. A horizon's goals and projects (v11, projects stored again in v12)

Until v10 projects were attached to horizons (`horizon_projects`, one span per
project and horizon, with a kind). Migration `011_goals_in_horizons.sql` (v10 → v11,
`multi-horizon-fix.md` item 9) replaces that: **a horizon contains its goals**.
Migration `012_horizon_projects.sql` (v11 → v12, item 14.2) brings back a simple,
editable project list per horizon (no spans, no kind):

```sql
CREATE TABLE horizon_projects (                      -- v12
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),
    project_id  TEXT NOT NULL REFERENCES projects (id),
    position    INTEGER NOT NULL,
    added_on    TEXT NOT NULL,                       -- the day it joined
    PRIMARY KEY (horizon_id, project_id)
);
```

- Every goal has exactly one horizon (`goals.horizon_id`, §4) and an optional kind
  (`growth` / `maintenance` / `process` / `limit`). `goal.add` requires `horizon_id`;
  a goal is never moved to another horizon.
- **A horizon's projects are stored** (v12) and edited with `horizon.project_add` /
  `horizon.project_remove` (CLI `salah horizon project add|remove H P [--yes]`).
  `HorizonView.projects: [{id, name, color, position, via_goal_ids}]` lists the live
  ones in position order; `via_goal_ids` are its goals (not ended before today, or the
  horizon's last day once ended) that count the project: through an include entry (the
  project, its epic, its routine) or as all work outside their exclude list.
- **Goals pick Counts from the horizon's projects.** `goal.add` without `include` and
  without `all_work` counts every project on the horizon (refused when it has none);
  an include entry whose project is not on the horizon (in `goal.add` or `goal.edit`)
  appends that project. Moving a routine or epic to another project changes nothing
  on the list.
- **Removing a project** takes it out of the include lists of the horizon's active
  goals from the current period's first day (a new scope set, like a scope edit; past
  periods keep theirs). A goal left with no include entry gets an empty set
  (`goal_scope` mode `none`, v12): it counts nothing and is flagged `needs_counts`
  until `goal.edit` gives it `include`; it is never made all work, ended or deleted.
  All-work goals are unchanged. `preview: true` lists the goals it would change and
  those left empty.
- **Renew** copies the project list to the successor in the same order.
- The v11 project join / edit / leave / remove methods stay gone.
- **Migration 012 back-fill** (the list v11 showed): each horizon gets the projects
  its live goals not ended before the migration day (or before the horizon's last day
  once it has ended) count with their latest scope set: include entries bring the project,
  an epic's project or a routine's project; an all-work goal brings every live,
  non-archived project outside its exclude list. Deleted projects are skipped. Order
  by name, `added_on` = the horizon's `start_day`. Only `horizon_projects` is written:
  goal scopes are not rewritten (an all-work goal stays all work), and sessions,
  goals and tiers are unchanged. `goal_scope` is rebuilt to accept mode `none`.
- **Checkpoints (one rule for every length)**, in horizon days, from the horizon's
  length `L` and interval `I = checkpoint_every`:
  - every multiple of `I` below `L` (all multiples when open-ended), plus `L` itself;
  - when `L ≤ I`: halfway `ceil(L / 2)` and `L`.
  Computed, never stored. Examples (default `I` = 100): 40 → 20, 40; 250 → 100, 200,
  250; 1000 → 100 … 1000; 3650 → 100 … 3600, 3650; open-ended → 100, 200, … (no
  final). "Quran 1000" from 2027-01-01: 2027-04-10 … 2029-09-26; "Career season" (40)
  from 2027-01-15: day 20 = 2027-02-03, day 40 = 2027-02-23.
- **Outcome tests** (decided 2026-12-02: a flag on the task):

  ```sql
  ALTER TABLE items ADD COLUMN outcome_test INTEGER NOT NULL DEFAULT 0
      CHECK (outcome_test IN (0, 1));
  ```

  Only a one-time task with a project may be marked (core rule). Its sessions' metric
  values (e.g. a "score") are the test results; Block, Horizon and checkpoint reports
  list them per project by day. Its minutes still count toward the project like any
  task. No measurement table.
- A paused or archived project (existing `project_pauses`) is neutral on those days.

### Excluded from all work

```sql
ALTER TABLE projects ADD COLUMN in_all_work INTEGER NOT NULL DEFAULT 1
    CHECK (in_all_work IN (0, 1));
```

- The user's exclusion list: any project with `in_all_work = 0` (e.g. KillingTime).
  It is independent of horizons and goal kinds; any project can be excluded.
- Its sessions leave the **all-work totals** (Statistics, Review and Insights headline
  minutes, report "all work" figures). Everything else is unchanged: the project keeps
  its own rows, filters and goals.
- The flag is a definition, not a promise: changing it re-reads all past periods of
  the all-work totals (no history row).
- Since v10 goals keep their own exclude lists (§4): the flag only **prefills** a new
  all-work goal's exclude list. Changing the flag later leaves existing goals alone.
- One meaning, no second source of truth: the flag defines the all-work *totals*;
  a goal's `goal_scope` excludes alone decide what that goal counts (matched by
  `Scope::counts` in `salah-domain`; the store's goal SQL only pre-filters). Goal
  values never read `in_all_work`.
- Edited with the project (`project.edit`, CLI `salah project edit <id> --all-work
  false`).

## 4. Goals

The current `goals` table is replaced. A goal keeps one identity; its tiers have their
own history, replacing the `replaces_id` chain.

```sql
CREATE TABLE goals (                                 -- v10: no scope columns
    id          TEXT PRIMARY KEY,
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),             -- v11
    kind        TEXT CHECK (kind IS NULL                            -- v11
                            OR kind IN ('growth', 'maintenance', 'process', 'limit')),
    period      TEXT NOT NULL CHECK (period IN ('day', 'week', 'month')),
    metric_id   TEXT REFERENCES metrics (id),        -- NULL: minutes
    direction   TEXT NOT NULL CHECK (direction IN ('at_least', 'at_most')),
    starts_on   TEXT NOT NULL,                       -- first day of its first period
    ends_on     TEXT,                                -- last day of its last period
    position    INTEGER NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    version     INTEGER NOT NULL CHECK (version >= 1),
    CHECK (ends_on IS NULL OR ends_on >= starts_on)
);

CREATE TABLE goal_tiers (
    goal_id    TEXT NOT NULL REFERENCES goals (id),
    from_day   TEXT NOT NULL,                        -- first day of a period
    floor      REAL CHECK (floor IS NULL OR floor >= 0),
    target     REAL NOT NULL CHECK (target > 0),     -- the standard
    ceiling    REAL,
    PRIMARY KEY (goal_id, from_day),
    CHECK (floor IS NULL OR floor <= target),
    CHECK (ceiling IS NULL OR ceiling >= target)
);

CREATE TABLE goal_scope (                            -- v10
    goal_id     TEXT NOT NULL REFERENCES goals (id),
    from_day    TEXT NOT NULL,                       -- first day of a period
    mode        TEXT NOT NULL CHECK (mode IN ('include', 'exclude', 'all', 'none')),  -- 'none': v12
    project_id  TEXT REFERENCES projects (id),
    epic_id     TEXT REFERENCES epics (id),
    item_id     TEXT REFERENCES items (id),          -- a routine only (core)
    CHECK ((project_id IS NOT NULL) + (epic_id IS NOT NULL) + (item_id IS NOT NULL)
           = (mode IN ('include', 'exclude')))
);
CREATE UNIQUE INDEX goal_scope_target ON goal_scope (goal_id, from_day, mode,
    COALESCE(project_id, ''), COALESCE(epic_id, ''), COALESCE(item_id, ''));
```

- **Scope lists.** The `goal_scope` rows of one `from_day` form the scope set of the
  periods from that day until the next `from_day`; a period reads the latest set whose
  `from_day` ≤ its first day (like tiers). A goal with no rows counts all work
  throughout. Each `include`/`exclude` row names exactly one project, epic or routine.
  `mode = 'all'` (no target, alone in its set) marks a change back to all work with
  nothing excluded; it is written only when an earlier set exists. `mode = 'none'` (v12,
  no target, alone in its set) is empty Counts: nothing counts. A set equal to the
  one in force before it writes no rows.
- **Counting.** A session counts when its stored project, epic or routine matches ANY
  include row (all work without include rows) and NO exclude row; each session counts
  once. A removed epic matches nothing. Work without a project counts only toward
  goals without include rows. Metric goals read the same sessions.
- **New goals.** `goal.add` writes the set at `starts_on`. Without `include` and
  `all_work` the include list is the horizon's projects (§3). An all-work goal
  (`all_work`, or an explicit empty `include`) without an explicit exclude list has it
  prefilled with the live projects whose `in_all_work = 0`; an explicit empty list is
  truly all work.
- **Edits.** `goal.edit` with `include`/`exclude` (full replacement lists; an omitted
  list keeps the current one) writes the set from the current period's first day,
  replacing that period's set. New targets must be live; kept targets may since have
  been removed. A target cannot be both included and excluded.
- **One active goal per rule:** no two live goals of one horizon covering the same
  period with the same scope set (order-insensitive), period and measure. The same rule
  may live in two horizons. Core checks it on add and on
  scope edits; `goals_one_per_rule` is dropped.
- **Pauses.** A goal is paused for a period when, on some day of it, every included
  project is paused (a routine's project as it stood that day). All-work goals never
  pause.
- **Horizons.** A goal belongs to exactly one horizon (v11). It colours a day only when
  its horizon runs that day; the day colour counts each goal once. Reports list goals
  grouped by horizon. Kind is editable with `goal.edit` (not historied).
- **Ending with a target.** Removing an epic or routine (or turning a routine into a
  one-time task) ends the active goals whose scope is exactly that one include. Goals
  that also count other targets keep running.
- A routine target must name a routine (`repeat != 'none'`); core rejects one-time
  tasks.
- `at_least`: floor optional (0 allowed: never red), ceiling optional. `at_most`: no
  floor; `target` = green limit, `ceiling` = yellow limit. Core enforces the floor rule
  (the direction lives on the goal row).
- `at_most` is allowed on minutes (the old `CHECK (metric_id IS NOT NULL OR direction =
  'at_least')` is dropped).
- **Tier edit** writes a `goal_tiers` row with `from_day` = the current period's first
  day (replacing that period's row if one exists). A period is scored with the latest
  row whose `from_day` ≤ the period's first day, so past periods keep their tiers.
  The goal row's `version` grows with each tier edit, so `changed.goals` still carries
  one entity.
- **End** sets `ends_on` to the last day of the current period. **Remove** (soft delete)
  only within the first period, as today. Since an ended goal still covers the current
  period, core also rejects a new goal on the same rule whose first period overlaps it.
- **Routine planned minutes.** Only a goal whose scope is exactly one included routine
  drives it (multi-target goals never do). A routine with such an active day-minutes goal has
  `items.planned_minutes` NULL; the planner plans the tier's `target` for that day. The
  existing `day_plan` snapshot freezes the number for past days. Without such a goal the
  routine keeps its own `planned_minutes`.
- A routine's day goal (scope exactly one included routine) is scored only on the
  routine's scheduled days; other days have no period.
- **States** (computed, never stored): `red`, `yellow`, `green`, `over`, `none` (metric
  goal without a value), `paused` (project paused/archived). They replace `met` in the protocol.

Migration from v7: each old goal becomes one new goal with one tier row (`target` from
the old row, no floor or ceiling); a `replaces_id` chain collapses into its first goal,
one tier row per live member at the member's `starts_on`, `ends_on` from the latest live
member (a chain whose latest successor was removed inside its first period stays live
and ends where the earlier member ended).
Old goals on one-time tasks are ended at their current `ends_on` or the migration day.

Migration from v9 (`010_goal_scopes.sql`, 2026-12-03): each project, epic or routine
goal becomes one include row at its `starts_on`. An all-work goal (which until v9 left
out projects with `in_all_work = 0`) gets one exclude row at its `starts_on` per
project with `in_all_work = 0` at migration time, so it reads the same values; it is
not converted otherwise. The goal row is rebuilt without its scope columns and
`goals_one_per_rule` is dropped. Tiers are untouched.

Migration from v10 (`011_goals_in_horizons.sql`, foreign keys off, table rebuild):
each goal gets `horizon_id`:

1. the live horizon that has the goal's included project attached (its include rows'
   projects, an epic's project, a routine's project), open spans first, then by
   horizon position;
2. else the first live horizon by position;
3. else a new open-ended horizon "Goals" (interval and block 100) starting on the
   earliest goal's `starts_on`, created already removed when only removed goals need it.

`kind` is copied from the span used in step 1 (NULL otherwise). Each attachment
decision moves to every goal of that review's horizon that counts the attachment's
project (decisions with no such goal are dropped). `horizon_projects` is dropped.
Sessions, tiers, scope rows, goal values and horizons are unchanged.

Migration from v11 (`012_horizon_projects.sql`, foreign keys off): creates and
back-fills `horizon_projects` (§3) and rebuilds `goal_scope` with mode `none`; every
existing row is copied unchanged.

Migration from v12 (`013_goal_guards.sql`, foreign keys off, 2026-12-03): database guards
behind the domain checks, which stay the primary ones.

- `goals.scope_key`: the canonical key of the goal's latest scope set (`include:` or
  `exclude:` entries such as `include:project:<id>`, space-joined in a fixed order;
  `all` for all work; NULL for empty Counts). Store code keeps it (`SCOPE_KEY` in
  `salah-store/src/goals.rs`, the same expression the back-fill uses). The unique
  partial index `goals_one_per_rule` on (horizon, period, measure, `scope_key`) covers
  live, not-ended goals. Of two such goals already on one rule, the later created ends
  with the period containing the migration day (or its own first period when it starts
  later), version + 1, like v8's ending of rejected v7 goals. When a project removal
  narrows a goal onto a rule another goal holds (the core allows it), its key is left
  NULL. The guard is coarser than the core rule in time: it compares latest scope sets,
  not the set in force on a day, and skips goals with an `ends_on`.
- Triggers on `goal_tiers` refuse a floor on an at_most goal; any such floor (none
  expected) is cleared first.
- `checkpoint_decisions` is rebuilt with `floor <= target` and `ceiling >= target`; a
  floor or ceiling on the wrong side (none expected) is dropped.
- `horizons` is rebuilt with a name that is not blank after trimming whitespace; a blank
  one (none expected) becomes `Horizon`.

Upgrade snapshots (`salah-store/src/migrations/backup.rs`): one per upgrade run, of the
file as it was before the run, named with that version (`salah.db.bak-v7-<ts>` for
v7 → v13). A successful run prunes older snapshots down to the newest three, its own
included, so a run never prunes its own snapshot. A failed run keeps its snapshot once
any step committed and prunes nothing; it removes the snapshot only if nothing was
migrated. A new file (version 0) gets none. Each step checks `foreign_key_check` before
and after itself and fails only on violations it added; earlier ones are logged to
stderr and kept.

## 5. ~~Excused days~~ (removed 2026-12-03)

The user removed excused days ("there is no excuse"): migration 009 drops
`excused_days`; a day with no work is simply red, the streak never skips a day, and week
and month tiers are never scaled. The v8 backup keeps the old rows.

## 6. Checkpoint reviews (per horizon, v9)

```sql
CREATE TABLE checkpoint_reviews (
    id                TEXT PRIMARY KEY,
    horizon_id        TEXT NOT NULL REFERENCES horizons (id),
    checkpoint        INTEGER NOT NULL CHECK (checkpoint >= 1),  -- horizon day number
    day               TEXT NOT NULL,                 -- the day the review was held
    note              TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 5000),
    focus_project_id  TEXT REFERENCES projects (id), -- focus until the next review
    horizon_decision  TEXT CHECK (horizon_decision IN ('renew', 'end')),  -- final only
    renew_length_days INTEGER CHECK (renew_length_days IS NULL
                                     OR renew_length_days BETWEEN 1 AND 36500),
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT,
    version           INTEGER NOT NULL CHECK (version >= 1)
);
CREATE UNIQUE INDEX checkpoint_reviews_once ON checkpoint_reviews (horizon_id, checkpoint)
    WHERE deleted_at IS NULL;

CREATE TABLE checkpoint_decisions (                  -- v11: per goal
    review_id  TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    goal_id    TEXT NOT NULL REFERENCES goals (id),
    decision   TEXT NOT NULL CHECK (decision IN ('keep', 'adjust', 'end', 'replace')),
    note       TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    floor      REAL,                                 -- adjust only: the new tiers
    target     REAL,
    ceiling    REAL,
    PRIMARY KEY (review_id, goal_id),
    CHECK (target IS NOT NULL OR (floor IS NULL AND ceiling IS NULL))
);
```

- **One review per horizon checkpoint**, covering all that horizon's goals (a decision
  per goal it lists; an unlisted goal is simply kept).
- A checkpoint `c` is **due** when the horizon has not ended, its Day N ≥ `c`, no live
  review holds `c`, and `c` comes after the latest reviewed checkpoint; the final
  checkpoint `L` is due whenever it is reached and unreviewed. Reviewing `c` passes the
  earlier unreviewed ones. Reviews whose checkpoint is no longer in the recomputed list
  (after an edit) stay as history and only count as "latest reviewed".
  `horizon.get.due`, `checkpoint.pending`, `status.horizons[].checkpoints_due` and
  `checkpoint.review` share this one rule.
- `horizon_decision` is required at the final checkpoint and refused elsewhere:
  - `end`: `ended_on` = the date of day `L`; its goals end that day;
  - `renew`: the horizon ends on day `L` (its goals with it) and a **successor
    horizon** starts the next day with the same name, outcome, interval, block length
    and position, length `renew_length_days` (or open-ended with `renew_open`; default:
    the same length). Each goal still active after the decisions is copied into it
    (scope, tiers after any adjust, kind, measure), starting on the first period start
    on or after `L + 1`.
- Per-goal decisions: `keep` only records; `adjust` records and, with tiers (`target`
  required, `floor`/`ceiling` optional), applies them like `goal.edit` from the current
  period; `end` and `replace` end the goal like `goal.end` (at the final checkpoint on
  day `L`); the new goal of a replace is added separately. Tiers are refused on other
  decisions. A goal that has already ended takes only `keep` or a tierless `adjust`.
- **Edit and delete** (user, 2026-12-03): `checkpoint.edit` rewrites the note, focus,
  decisions and horizon decision; `checkpoint.remove` soft-deletes the review. Both
  change only the record (edited tiers are recorded, not applied): goals it ended or
  adjusted, the horizon it ended and a successor it
  created stay (deleting a renew review never deletes the successor). A deleted review's
  checkpoint can be due again if the horizon still runs.
- Outcome-test values and block adherence are computed for the page, not stored.

Migration from v8: each horizon gets name `Horizon`, open-ended, interval 100, its
`block_days`. If all its live spans share one fixed length and interval those move to
the horizon, otherwise it stays open-ended (interval of its first span). Span outcomes
are dropped except the first one, which becomes the horizon outcome. Each v8 review
takes the highest checkpoint of its decisions; live reviews landing on the same
checkpoint merge into the earliest (the later rows stay as deleted history); `renew`
decisions become `keep` (the span renewal already happened). The live database had no
horizon rows.

## 7. Computed, not stored

| Figure | Rule |
|---|---|
| Day N, block, checkpoints, due | per horizon, from `horizons` and its live reviews; a fixed horizon past Day L without a final review keeps Day L and `final_review_due` |
| Goal state per period | tiers in force × value from sessions |
| Day colour | worst state over the active day goals of every horizon running that day (each goal once, only on days its own horizon runs, never after its effective last day: `ended_on` or Day L); `over` = green with a flag; no goals → no colour |
| A horizon's projects | stored since v12 (§3); `via_goal_ids` computed from its goals |
| Streak | consecutive closed non-red days back from yesterday while some horizon runs; today adds 1 once it is not red; days a fixed horizon past Day L awaits its final review are skipped |
| All-work totals (and the prefill of a new all-work goal's exclude list) | sessions of projects with `in_all_work = 1`, plus sessions without a project |
| Reports | `report.day` (one day, every horizon), `report.horizons` (one card per horizon) and `report.series` (one horizon over a Day / Week / Month / Block / All / Custom range, drawn as line charts) read the same session rows as `stats.table` |

The streak walks back over the running days; it is computed per `status.get`.

## 8. Protocol entities

New `changed` entities: `horizons` (`memberships` removed in v11; goals carry
`horizon_id`),
`checkpoint_reviews` (`excused_days` removed 2026-12-03). `goals` keeps its name with the new shape
(`floor`, `target`, `ceiling`, `tiers` history in `goals.history`). Exact methods are
specified per stage in `docs/protocol-v1.md`.

## Decisions needed before 1.1

1. ~~Horizon start~~ Decided 2026-12-02: **2027-01-01** (Day 100 = 2027-04-10, 250 =
   2027-09-07, 500 = 2028-05-14, 750 = 2029-01-19, 1000 = 2029-09-26).
   Amended 2026-12-02: the horizon is only the shared clock; **each goal has its own
   length** (50 days … 10 years, or open-ended) **and its own checkpoints** (§2, §3, §6).
   Amended again 2026-12-02: checkpoints follow one rule — every 100 goal days (editable
   interval) plus the final day; goals of 100 days or less get halfway + end. No
   percentage checkpoints, no stored checkpoint list.
2. ~~`limit` projects leave all-work totals and all-work goals?~~ Decided 2026-12-02: a
   per-project exclusion list (`projects.in_all_work`, §3), not tied to `limit`.
3. Floor optional on `at_least` goals: assumed yes (Career 0 / 60 / —).
4. ~~Task moves~~ Decided 2026-12-02: settle buffer, assignment only, default 7 days (§1).
5. ~~Outcome tests~~ Decided 2026-12-02: `items.outcome_test` flag (§3).
