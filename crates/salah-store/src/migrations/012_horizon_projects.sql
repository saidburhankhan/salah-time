-- Schema v12: projects belong to the horizon again (multi-horizon-fix item 14).
--
-- A horizon keeps its own editable project list. Goals pick their Counts from
-- it; removing a project from the horizon removes it from its goals' Counts
-- and a goal left with nothing counts nothing (goal_scope mode 'none') until
-- the user gives it Counts again. It is never silently made all work.

-- 1. The stored list, one row per horizon and project.
CREATE TABLE horizon_projects (
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),
    project_id  TEXT NOT NULL REFERENCES projects (id),
    position    INTEGER NOT NULL,
    added_on    TEXT NOT NULL,
    PRIMARY KEY (horizon_id, project_id)
);
CREATE INDEX horizon_projects_by_project ON horizon_projects (project_id);

-- 2. The back-fill runs after this file with the migration day (see
--    BACKFILL_HORIZON_PROJECTS in migrations.rs).

-- 3. goal_scope gains mode 'none': a goal whose Counts were emptied by a
--    project removal counts nothing from that period on.
CREATE TABLE goal_scope_new (
    goal_id     TEXT NOT NULL REFERENCES goals (id),
    from_day    TEXT NOT NULL,
    mode        TEXT NOT NULL CHECK (mode IN ('include', 'exclude', 'all', 'none')),
    project_id  TEXT REFERENCES projects (id),
    epic_id     TEXT REFERENCES epics (id),
    item_id     TEXT REFERENCES items (id),
    CHECK ((project_id IS NOT NULL) + (epic_id IS NOT NULL) + (item_id IS NOT NULL)
           = (mode IN ('include', 'exclude')))
);
INSERT INTO goal_scope_new (goal_id, from_day, mode, project_id, epic_id, item_id)
SELECT goal_id, from_day, mode, project_id, epic_id, item_id FROM goal_scope ORDER BY rowid;
DROP INDEX goal_scope_target;
DROP TABLE goal_scope;
ALTER TABLE goal_scope_new RENAME TO goal_scope;
CREATE UNIQUE INDEX goal_scope_target ON goal_scope (goal_id, from_day, mode,
    COALESCE(project_id, ''), COALESCE(epic_id, ''), COALESCE(item_id, ''));
