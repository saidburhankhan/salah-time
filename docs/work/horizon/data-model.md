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

## 2. Horizon

```sql
CREATE TABLE horizons (
    id           TEXT PRIMARY KEY,
    start_day    TEXT NOT NULL,                          -- Day 1 of the shared clock
    block_days   INTEGER NOT NULL DEFAULT 100 CHECK (block_days BETWEEN 7 AND 365),
    ended_on     TEXT,                                   -- NULL = the active horizon
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT,
    version      INTEGER NOT NULL CHECK (version >= 1),
    CHECK (ended_on IS NULL OR ended_on >= start_day)
);
CREATE UNIQUE INDEX horizons_active ON horizons ((1))
    WHERE ended_on IS NULL AND deleted_at IS NULL;
```

- **The horizon is only the shared clock**: Day N and blocks. It has **no length and
  no checkpoints**; every goal has its own length and checkpoints (§3), from 50 days to
  10 years or open-ended (decided 2026-12-02).
- Day N of day `d` = `d − start_day + 1`. Block k (1-based) = days
  `block_days·(k−1)+1 .. block_days·k`. Blocks are derived, never stored, and feed the
  Block report.
- `start_day` may be edited only before Day 1 (otherwise numbering and blocks would
  shift). Before Day 1, status shows "starts in N days".
- One active horizon; earlier ones remain (ended), for a future second horizon. No
  feature in this plan reads an ended horizon.

## 3. Projects in the horizon

```sql
CREATE TABLE horizon_projects (
    id              TEXT PRIMARY KEY,
    horizon_id      TEXT NOT NULL REFERENCES horizons (id),
    project_id      TEXT NOT NULL REFERENCES projects (id),
    kind            TEXT NOT NULL
                    CHECK (kind IN ('growth', 'maintenance', 'process', 'limit')),
    outcome         TEXT CHECK (outcome IS NULL OR length(outcome) BETWEEN 1 AND 200),
    joined_on       TEXT NOT NULL,                      -- the goal's Day 1
    length_days     INTEGER CHECK (length_days IS NULL OR length_days BETWEEN 1 AND 36500),
                                                        -- NULL = open-ended
    checkpoint_every INTEGER NOT NULL DEFAULT 100 CHECK (checkpoint_every >= 1),
    left_on         TEXT,                               -- NULL = still in the horizon
    position        INTEGER NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    deleted_at      TEXT,
    version         INTEGER NOT NULL CHECK (version >= 1),
    CHECK (left_on IS NULL OR left_on >= joined_on)
);
CREATE UNIQUE INDEX horizon_projects_open ON horizon_projects (horizon_id, project_id)
    WHERE left_on IS NULL AND deleted_at IS NULL;
```

- **Each goal has its own length and checkpoints.** Goal day `n` of day `d` =
  `d − joined_on + 1`; a fixed goal ends on goal day `length_days`.
- **Checkpoints (decided 2026-12-02, one simple rule for every length).** A checkpoint
  is a rare stop to test the result and decide about the goal; daily, weekly and
  monthly reports exist for every goal regardless of checkpoints. With interval
  `I = checkpoint_every` (default 100) and length `L`:
  - every multiple of `I` below `L` (all multiples when open-ended), plus `L` itself;
  - when `L ≤ I`: halfway `ceil(L / 2)` and `L`.
  Computed, never stored. Examples (default `I` = 100):
  - 40 days → 20, 40
  - 250 days → 100, 200, 250
  - 1000 days → 100, 200, …, 1000
  - 3650 days → 100, 200, …, 3600, 3650
  - open-ended → 100, 200, 300, … (no final checkpoint)
- A row is one span of membership; its goal days count from its `joined_on`. `kind`,
  `outcome`, `position`, `length_days` and `checkpoint_every` are edited in place (none
  of them scores a period). Decisions already recorded keep their checkpoint numbers;
  `length_days` at or below the span's highest decided checkpoint is rejected
  (validation), so the final checkpoint always comes after every decision.
- A checkpoint decision `end` closes the row; `replace` closes it and the user joins
  another project; `renew` (final checkpoint only) closes it and opens a new span from
  the next day with a new length, so the goal starts again at goal day 1. A decision on
  the final checkpoint `L` closes the row with `left_on` = the date of goal day `L` (the
  goal lasts its full length, however late the review); an intermediate `end` /
  `replace` closes it with `left_on` = yesterday (as `project.leave`).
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
  It is independent of horizon membership and `kind`; any project can be excluded.
- Its sessions leave **all-work goals** and **all-work totals** (Statistics, Review and
  Insights headline minutes, report "all work" figures). Everything else is unchanged:
  the project keeps its own rows, filters and project/epic/routine goals.
- The flag is a definition, not a promise: changing it re-reads all past periods of
  all-work goals and totals (no history row).
- Edited with the project (`project.edit`, CLI `salah project edit <id> --all-work
  false`).

## 4. Goals

The current `goals` table is replaced. A goal keeps one identity; its tiers have their
own history, replacing the `replaces_id` chain.

```sql
CREATE TABLE goals (
    id          TEXT PRIMARY KEY,
    project_id  TEXT REFERENCES projects (id),
    epic_id     TEXT REFERENCES epics (id),
    item_id     TEXT REFERENCES items (id),          -- a routine only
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
    CHECK ((project_id IS NOT NULL) + (epic_id IS NOT NULL) + (item_id IS NOT NULL) <= 1),
    CHECK (ends_on IS NULL OR ends_on >= starts_on)
);
CREATE UNIQUE INDEX goals_one_per_rule ON goals (
    COALESCE(project_id, ''), COALESCE(epic_id, ''), COALESCE(item_id, ''),
    period, COALESCE(metric_id, ''))
    WHERE ends_on IS NULL AND deleted_at IS NULL;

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
```

- No scope ids = all work. `item_id` must name a routine (`repeat != 'none'`); core
  rejects one-time tasks.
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
- **Routine planned minutes.** A routine with an active day-minutes goal has
  `items.planned_minutes` NULL; the planner plans the tier's `target` for that day. The
  existing `day_plan` snapshot freezes the number for past days. Without such a goal the
  routine keeps its own `planned_minutes`.
- A routine's day goal is scored only on the routine's scheduled days; other days have
  no period.
- **States** (computed, never stored): `red`, `yellow`, `green`, `over`, `none` (metric
  goal without a value), `paused` (project paused/archived, or excused day for a day
  goal). They replace `met` in the protocol.

Migration from v7: each old goal becomes one new goal with one tier row (`target` from
the old row, no floor or ceiling); a `replaces_id` chain collapses into its first goal,
one tier row per live member at the member's `starts_on`, `ends_on` from the latest live
member (a chain whose latest successor was removed inside its first period stays live
and ends where the earlier member ended).
Old goals on one-time tasks are ended at their current `ends_on` or the migration day.

## 5. Excused days

```sql
CREATE TABLE excused_days (
    id          TEXT PRIMARY KEY,
    day         TEXT NOT NULL,
    reason      TEXT NOT NULL CHECK (reason IN ('sick', 'travel', 'other')),
    note        TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    version     INTEGER NOT NULL CHECK (version >= 1)
);
CREATE UNIQUE INDEX excused_days_by_day ON excused_days (day) WHERE deleted_at IS NULL;
```

- An excused day is neutral for every day goal and skips the streak.
- A week or month goal's tiers scale by `non-excused days / days in period` when its
  measure sums (minutes, or a metric with rollup `sum`); an average (rollup `avg`, e.g.
  focus) is never scaled. A fully excused period is `paused`.
- Work done on an excused day still counts in totals and statistics.

## 6. Checkpoint reviews

```sql
CREATE TABLE checkpoint_reviews (
    id                TEXT PRIMARY KEY,
    horizon_id        TEXT NOT NULL REFERENCES horizons (id),
    day               TEXT NOT NULL,                 -- the day the review was held
    note              TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 5000),
    focus_project_id  TEXT REFERENCES projects (id), -- focus until the next review
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT,
    version           INTEGER NOT NULL CHECK (version >= 1)
);

CREATE TABLE checkpoint_decisions (
    review_id           TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    horizon_project_id  TEXT NOT NULL REFERENCES horizon_projects (id),
    checkpoint          INTEGER NOT NULL CHECK (checkpoint >= 1),   -- goal-day number
    decision            TEXT NOT NULL
                        CHECK (decision IN ('keep', 'adjust', 'end', 'replace', 'renew')),
    note                TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    PRIMARY KEY (review_id, horizon_project_id)
);
CREATE UNIQUE INDEX checkpoint_decisions_once
    ON checkpoint_decisions (horizon_project_id, checkpoint);
```

- A goal's checkpoint is **due** when its goal day ≥ the checkpoint, no decision exists
  for it and it comes after the span's latest decided checkpoint; the final checkpoint
  `L` is due whenever it is reached and undecided, even past a higher decision made
  under an older `checkpoint_every`. Every stored decision of the span counts, whatever
  interval it was made under; `horizon.get.due`, `checkpoint.pending`,
  `status.horizon.checkpoints_due` and `checkpoint.review` share this one rule. All due checkpoints of all goals are reviewed together in one review,
  so the user holds one review, not one per goal.
- Intermediate checkpoints allow `keep` / `adjust` / `end` / `replace`; a final
  checkpoint (goal day = `length_days`) allows `renew` / `end` / `replace`.
- Saving `end` / `replace` / `renew` closes the membership in the same transaction
  (`renew` also opens the next span); `adjust` only records the decision (tiers are
  edited with `goal.edit`).
- Outcome-test values and block adherence are computed for the page, not stored.

## 7. Computed, not stored

| Figure | Rule |
|---|---|
| Day N, block | from `horizons` |
| Goal day n / length, next checkpoint per goal, due checkpoints | from `horizon_projects` and `checkpoint_decisions` |
| Goal state per period | tiers in force × value from sessions |
| Day colour | worst state over active day goals of horizon projects (project/epic/routine scope inside a member project, plus all-work goals); `over` = green with a flag; no goals → no colour |
| Streak | consecutive closed non-red days back from yesterday, stopping at Day 1; excused days skip; today adds 1 once it is not red |
| All-work totals and goals | sessions of projects with `in_all_work = 1`, plus sessions without a project |
| Reports | Day / Week / Month / Block / Horizon read the same session rows as `stats.table` |

The streak walks at most the days since `start_day`; it is computed per `status.get` and
cached in the daemon by revision if measurements show a need.

## 8. Protocol entities

New `changed` entities: `horizon` (the horizon and its `horizon_projects`),
`excused_days`, `checkpoint_reviews`. `goals` keeps its name with the new shape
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
