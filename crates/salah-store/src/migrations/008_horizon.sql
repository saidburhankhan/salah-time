-- Horizon (docs/work/horizon/data-model.md): stored session assignment, the 1000-day
-- horizon and its projects, goals with tiers, excused days and checkpoint reviews.

-- 1. Every task session stores its task's current project and live epic; from v8 on
-- reads use the stored assignment.
UPDATE sessions SET
    project_id = (SELECT i.project_id FROM items i WHERE i.id = sessions.item_id),
    epic_id    = (SELECT e.id FROM items i JOIN epics e
                  ON e.id = i.epic_id AND e.deleted_at IS NULL
                  WHERE i.id = sessions.item_id)
WHERE item_id IS NOT NULL;

-- 3. The user's exclusion list for all-work totals and goals; outcome-test tasks.
ALTER TABLE projects ADD COLUMN in_all_work INTEGER NOT NULL DEFAULT 1
    CHECK (in_all_work IN (0, 1));
ALTER TABLE items ADD COLUMN outcome_test INTEGER NOT NULL DEFAULT 0
    CHECK (outcome_test IN (0, 1));

-- 2. One active horizon: only the shared clock (Day N and blocks).
CREATE TABLE horizons (
    id           TEXT PRIMARY KEY,
    start_day    TEXT NOT NULL,
    block_days   INTEGER NOT NULL DEFAULT 100 CHECK (block_days BETWEEN 7 AND 365),
    ended_on     TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT,
    version      INTEGER NOT NULL CHECK (version >= 1),
    CHECK (ended_on IS NULL OR ended_on >= start_day)
);
CREATE UNIQUE INDEX horizons_active ON horizons ((1))
    WHERE ended_on IS NULL AND deleted_at IS NULL;

-- 3. Spans of project membership; each is a goal with its own length. Checkpoints
-- are computed from length_days and checkpoint_every, never stored.
CREATE TABLE horizon_projects (
    id          TEXT PRIMARY KEY,
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),
    project_id  TEXT NOT NULL REFERENCES projects (id),
    kind        TEXT NOT NULL CHECK (kind IN ('growth', 'maintenance', 'process', 'limit')),
    outcome     TEXT CHECK (outcome IS NULL OR length(outcome) BETWEEN 1 AND 200),
    joined_on   TEXT NOT NULL,
    length_days INTEGER CHECK (length_days IS NULL OR length_days BETWEEN 1 AND 36500),
    checkpoint_every INTEGER NOT NULL DEFAULT 100 CHECK (checkpoint_every >= 1),
    left_on     TEXT,
    position    INTEGER NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    version     INTEGER NOT NULL CHECK (version >= 1),
    CHECK (left_on IS NULL OR left_on >= joined_on)
);
CREATE UNIQUE INDEX horizon_projects_open ON horizon_projects (horizon_id, project_id)
    WHERE left_on IS NULL AND deleted_at IS NULL;
CREATE INDEX horizon_projects_by_project ON horizon_projects (project_id, joined_on);

-- 4. Goals keep one identity; tiers carry their history. A v7 edit chain collapses
-- into its first goal with one tier row per live member.
CREATE TABLE goals_new (
    id          TEXT PRIMARY KEY,
    project_id  TEXT REFERENCES projects (id),
    epic_id     TEXT REFERENCES epics (id),
    item_id     TEXT REFERENCES items (id),
    period      TEXT NOT NULL CHECK (period IN ('day', 'week', 'month')),
    metric_id   TEXT REFERENCES metrics (id),
    direction   TEXT NOT NULL CHECK (direction IN ('at_least', 'at_most')),
    starts_on   TEXT NOT NULL,
    ends_on     TEXT,
    position    INTEGER NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    version     INTEGER NOT NULL CHECK (version >= 1),
    CHECK ((project_id IS NOT NULL) + (epic_id IS NOT NULL) + (item_id IS NOT NULL) <= 1),
    CHECK (ends_on IS NULL OR ends_on >= starts_on)
);

CREATE TEMP TABLE goal_chain AS
WITH RECURSIVE chain(id, root) AS (
    SELECT id, id FROM goals WHERE replaces_id IS NULL
    UNION ALL
    SELECT g.id, c.root FROM goals g JOIN chain c ON g.replaces_id = c.id
)
SELECT c.id, c.root FROM chain c;

-- A v7 edit inside a goal's first period soft-deletes the old row and keeps a live
-- successor, so a chain is live when any member is; its tiers are its live members.
CREATE TEMP TABLE goal_live AS
SELECT c.root, m.id, m.starts_on, m.ends_on, m.created_at, m.target
FROM goal_chain c JOIN goals m ON m.id = c.id WHERE m.deleted_at IS NULL;

INSERT INTO goals_new (id, project_id, epic_id, item_id, period, metric_id, direction,
                       starts_on, ends_on, position, created_at, updated_at, deleted_at, version)
SELECT r.id, r.project_id, r.epic_id, r.item_id, r.period, r.metric_id, r.direction,
       COALESCE((SELECT MIN(l.starts_on) FROM goal_live l WHERE l.root = r.id), r.starts_on),
       CASE WHEN EXISTS (SELECT 1 FROM goal_live l WHERE l.root = r.id)
            THEN (SELECT l.ends_on FROM goal_live l WHERE l.root = r.id
                  ORDER BY l.starts_on DESC, l.created_at DESC LIMIT 1)
            ELSE r.ends_on END,
       r.position, r.created_at,
       (SELECT MAX(m.updated_at) FROM goal_chain c JOIN goals m ON m.id = c.id
        WHERE c.root = r.id),
       CASE WHEN EXISTS (SELECT 1 FROM goal_live l WHERE l.root = r.id)
            THEN NULL ELSE r.deleted_at END,
       (SELECT SUM(m.version) FROM goal_chain c JOIN goals m ON m.id = c.id
        WHERE c.root = r.id)
FROM goals r WHERE r.replaces_id IS NULL;

CREATE TABLE goal_tiers_new (
    goal_id   TEXT NOT NULL,
    from_day  TEXT NOT NULL,
    target    REAL NOT NULL
);
INSERT INTO goal_tiers_new (goal_id, from_day, target)
SELECT root, starts_on, target FROM goal_live ORDER BY starts_on, created_at;
INSERT INTO goal_tiers_new (goal_id, from_day, target)
SELECT r.id, r.starts_on, r.target FROM goals r
WHERE r.replaces_id IS NULL AND NOT EXISTS (SELECT 1 FROM goal_live l WHERE l.root = r.id);
DROP TABLE goal_live;
DROP TABLE goal_chain;

DROP INDEX goals_active;
DROP TABLE goals;
ALTER TABLE goals_new RENAME TO goals;
CREATE INDEX goals_active ON goals (ends_on, deleted_at);
-- goals_one_per_rule is created by the runner after it ends v7 goals that the new
-- rules reject (one-time tasks, a second active goal on one rule).

CREATE TABLE goal_tiers (
    goal_id   TEXT NOT NULL REFERENCES goals (id),
    from_day  TEXT NOT NULL,
    floor     REAL CHECK (floor IS NULL OR floor >= 0),
    target    REAL NOT NULL CHECK (target > 0),
    ceiling   REAL,
    PRIMARY KEY (goal_id, from_day),
    CHECK (floor IS NULL OR floor <= target),
    CHECK (ceiling IS NULL OR ceiling >= target)
);
INSERT OR REPLACE INTO goal_tiers (goal_id, from_day, target)
SELECT goal_id, from_day, target FROM goal_tiers_new ORDER BY rowid;
DROP TABLE goal_tiers_new;

-- 5. Excused days.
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

-- 6. Checkpoint reviews: one review holds every due checkpoint of every goal.
CREATE TABLE checkpoint_reviews (
    id                TEXT PRIMARY KEY,
    horizon_id        TEXT NOT NULL REFERENCES horizons (id),
    day               TEXT NOT NULL,
    note              TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 5000),
    focus_project_id  TEXT REFERENCES projects (id),
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT,
    version           INTEGER NOT NULL CHECK (version >= 1)
);

CREATE TABLE checkpoint_decisions (
    review_id           TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    horizon_project_id  TEXT NOT NULL REFERENCES horizon_projects (id),
    checkpoint          INTEGER NOT NULL CHECK (checkpoint >= 1),
    decision            TEXT NOT NULL
                        CHECK (decision IN ('keep', 'adjust', 'end', 'replace', 'renew')),
    note                TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    PRIMARY KEY (review_id, horizon_project_id)
);
CREATE UNIQUE INDEX checkpoint_decisions_once
    ON checkpoint_decisions (horizon_project_id, checkpoint);
