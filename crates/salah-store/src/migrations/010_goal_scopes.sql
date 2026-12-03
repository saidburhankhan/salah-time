-- Schema v10: goals choose what they count with include and exclude lists.
--
-- goal_scope holds a goal's scope history like goal_tiers holds its tiers: the
-- rows of one from_day (the first day of a period) form that period's scope set
-- until the next from_day. Each row names exactly one project, epic or routine.
-- mode 'all' (no target, alone in its set) marks a change back to all work with
-- nothing excluded. A goal without rows counts all work throughout.
CREATE TABLE goal_scope (
    goal_id     TEXT NOT NULL REFERENCES goals (id),
    from_day    TEXT NOT NULL,
    mode        TEXT NOT NULL CHECK (mode IN ('include', 'exclude', 'all')),
    project_id  TEXT REFERENCES projects (id),
    epic_id     TEXT REFERENCES epics (id),
    item_id     TEXT REFERENCES items (id),          -- a routine only (core)
    CHECK ((project_id IS NOT NULL) + (epic_id IS NOT NULL) + (item_id IS NOT NULL)
           = (mode <> 'all'))
);
CREATE UNIQUE INDEX goal_scope_target ON goal_scope (goal_id, from_day, mode,
    COALESCE(project_id, ''), COALESCE(epic_id, ''), COALESCE(item_id, ''));

-- A project, epic or routine goal becomes one include row at its first day.
INSERT INTO goal_scope (goal_id, from_day, mode, project_id, epic_id, item_id)
SELECT id, starts_on, 'include', project_id, epic_id, item_id FROM goals
WHERE project_id IS NOT NULL OR epic_id IS NOT NULL OR item_id IS NOT NULL
ORDER BY rowid;

-- An all-work goal left out projects with in_all_work = 0 until now. To keep
-- reading the same values it excludes the projects excluded at migration time.
INSERT INTO goal_scope (goal_id, from_day, mode, project_id)
SELECT g.id, g.starts_on, 'exclude', p.id FROM goals g JOIN projects p ON p.in_all_work = 0
WHERE g.project_id IS NULL AND g.epic_id IS NULL AND g.item_id IS NULL
ORDER BY g.rowid, p.id;

-- The goal row loses its scope columns and goals_one_per_rule: core rejects a
-- second active goal with the same scope set, period and measure.
CREATE TABLE goals_new (
    id          TEXT PRIMARY KEY,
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
    CHECK (ends_on IS NULL OR ends_on >= starts_on)
);
INSERT INTO goals_new (id, period, metric_id, direction, starts_on, ends_on, position,
                       created_at, updated_at, deleted_at, version)
SELECT id, period, metric_id, direction, starts_on, ends_on, position,
       created_at, updated_at, deleted_at, version
FROM goals ORDER BY rowid;
DROP INDEX goals_active;
DROP TABLE goals;
ALTER TABLE goals_new RENAME TO goals;
CREATE INDEX goals_active ON goals (ends_on, deleted_at);
