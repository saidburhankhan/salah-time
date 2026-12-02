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
    start_day    TEXT NOT NULL,                          -- Day 1
    length       INTEGER NOT NULL CHECK (length BETWEEN 100 AND 3650),
    checkpoints  TEXT NOT NULL,                          -- JSON array of day numbers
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

- Default `length` 1000, `checkpoints` `[100,250,500,750,1000]`; core validates the
  array: strictly ascending integers in `1..=length`, last = `length`.
- Day N of day `d` = `d − start_day + 1`. Block k (1-based) = days `100(k−1)+1 ..
  100k`; the last block may be short. Blocks are derived, never stored.
- `start_day` may be edited only before Day 1 (otherwise numbering and blocks would
  shift under existing reviews). Before Day 1, status shows "starts in N days".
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
    joined_on       TEXT NOT NULL,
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

- A row is one span of membership. Changing `kind` closes the open row (`left_on` =
  yesterday) and opens a new one from today, so past days keep their kind. `outcome`
  and `position` are edited in place (they describe, not score).
- A checkpoint decision `end` closes the row; `replace` closes it and the user joins
  another project.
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
one tier row per member at the member's `starts_on`, `ends_on` from the last member.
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
- A week or month goal's tiers scale by `non-excused days / days in period` (a fully
  excused period is `paused`).
- Work done on an excused day still counts in totals and statistics.

## 6. Checkpoint reviews

```sql
CREATE TABLE checkpoint_reviews (
    id                TEXT PRIMARY KEY,
    horizon_id        TEXT NOT NULL REFERENCES horizons (id),
    checkpoint        INTEGER NOT NULL,              -- day number from horizons.checkpoints
    note              TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 5000),
    focus_project_id  TEXT REFERENCES projects (id), -- focus for the next block
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT,
    version           INTEGER NOT NULL CHECK (version >= 1)
);
CREATE UNIQUE INDEX checkpoint_reviews_once ON checkpoint_reviews (horizon_id, checkpoint)
    WHERE deleted_at IS NULL;

CREATE TABLE checkpoint_decisions (
    review_id   TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    project_id  TEXT NOT NULL REFERENCES projects (id),
    decision    TEXT NOT NULL CHECK (decision IN ('keep', 'adjust', 'end', 'replace')),
    note        TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    PRIMARY KEY (review_id, project_id)
);
```

- Offered when Day N ≥ the checkpoint and no review exists for it.
- Saving `end`/`replace` closes the project's membership in the same transaction;
  `adjust` only records the decision (tiers are edited with `goal.edit`).
- Outcome-test values and block adherence are computed for the page, not stored.

## 7. Computed, not stored

| Figure | Rule |
|---|---|
| Day N, block, next checkpoint | from `horizons` |
| Goal state per period | tiers in force × value from sessions |
| Day colour | worst state over active day goals of horizon projects (project/epic/routine scope inside a member project, plus all-work goals); `over` = green with a flag; no goals → no colour |
| Streak | consecutive closed non-red days back from yesterday, stopping at Day 1; excused days skip; today adds 1 once it is not red |
| All-work totals and goals | sessions of projects with `in_all_work = 1`, plus sessions without a project |
| Reports | Day / Week / Month / Block / Horizon read the same session rows as `stats.table` |

The streak walks at most `length` days of day goals; it is computed per `status.get` and
cached in the daemon by revision if measurements show a need.

## 8. Protocol entities

New `changed` entities: `horizon` (the horizon and its `horizon_projects`),
`excused_days`, `checkpoint_reviews`. `goals` keeps its name with the new shape
(`floor`, `target`, `ceiling`, `tiers` history in `goals.history`). Exact methods are
specified per stage in `docs/protocol-v1.md`.

## Decisions needed before 1.1

1. ~~Horizon start~~ Decided 2026-12-02: **2027-01-01** (Day 100 = 2027-04-10, 250 =
   2027-09-07, 500 = 2028-05-14, 750 = 2029-01-19, 1000 = 2029-09-26).
2. ~~`limit` projects leave all-work totals and all-work goals?~~ Decided 2026-12-02: a
   per-project exclusion list (`projects.in_all_work`, §3), not tied to `limit`.
3. Floor optional on `at_least` goals: assumed yes (Career 0 / 60 / —).
4. ~~Task moves~~ Decided 2026-12-02: settle buffer, assignment only, default 7 days (§1).
5. ~~Outcome tests~~ Decided 2026-12-02: `items.outcome_test` flag (§3).
