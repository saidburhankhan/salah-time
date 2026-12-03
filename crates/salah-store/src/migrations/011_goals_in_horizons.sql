-- Schema v11: a horizon contains its goals (multi-horizon-fix item 9).
--
-- Every goal belongs to exactly one horizon (goals.horizon_id NOT NULL) and
-- carries the optional kind that the project attachment used to carry.
-- horizon_projects is dropped: a horizon's projects are derived from its
-- goals' include lists. Checkpoint decisions are made per goal.

-- 1. The horizon each goal goes to. First the horizon that has one of the
--    goal's included projects attached (an epic's or routine's project
--    counts): live attachments of live horizons, open spans first, then by
--    horizon position and span position. The kind comes from that span.
CREATE TEMP TABLE goal_project AS
SELECT DISTINCT s.goal_id,
       COALESCE(s.project_id,
                (SELECT e.project_id FROM epics e WHERE e.id = s.epic_id),
                (SELECT i.project_id FROM items i WHERE i.id = s.item_id)) AS project_id
FROM goal_scope s WHERE s.mode = 'include';

CREATE TEMP TABLE goal_home AS
SELECT g.id AS goal_id,
       (SELECT m.id FROM horizon_projects m JOIN horizons h ON h.id = m.horizon_id
        JOIN goal_project gp ON gp.goal_id = g.id AND gp.project_id = m.project_id
        WHERE m.deleted_at IS NULL AND h.deleted_at IS NULL
        ORDER BY (m.left_on IS NULL) DESC, h.position, h.start_day, h.created_at, h.id,
                 m.position, m.joined_on, m.id
        LIMIT 1) AS span_id,
       NULL AS horizon_id
FROM goals g;
UPDATE goal_home SET horizon_id =
    (SELECT m.horizon_id FROM horizon_projects m WHERE m.id = goal_home.span_id)
WHERE span_id IS NOT NULL;

-- 2. Otherwise the first live horizon by position.
UPDATE goal_home SET horizon_id =
    (SELECT h.id FROM horizons h WHERE h.deleted_at IS NULL
     ORDER BY h.position, h.start_day, h.created_at, h.id LIMIT 1)
WHERE horizon_id IS NULL;

-- 3. Without any live horizon: one open-ended horizon "Goals" from the
--    earliest goal's first day. When every goal it would hold is removed it
--    is created removed too, so no empty horizon appears.
INSERT INTO horizons (id, name, start_day, length_days, checkpoint_every, block_days,
                      outcome, position, ended_on, created_at, updated_at, deleted_at, version)
SELECT lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' ||
             substr(hex(randomblob(2)), 2) || '-a' || substr(hex(randomblob(2)), 2) || '-' ||
             hex(randomblob(6))),
       'Goals',
       (SELECT MIN(g.starts_on) FROM goals g JOIN goal_home gh ON gh.goal_id = g.id
        WHERE gh.horizon_id IS NULL),
       NULL, 100, 100, NULL,
       (SELECT COALESCE(MAX(position) + 1, 0) FROM horizons),
       NULL,
       strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
       strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
       CASE WHEN EXISTS (SELECT 1 FROM goals g JOIN goal_home gh ON gh.goal_id = g.id
                         WHERE gh.horizon_id IS NULL AND g.deleted_at IS NULL)
            THEN NULL ELSE strftime('%Y-%m-%dT%H:%M:%fZ', 'now') END,
       1
WHERE EXISTS (SELECT 1 FROM goal_home WHERE horizon_id IS NULL);
UPDATE goal_home SET horizon_id =
    (SELECT h.id FROM horizons h WHERE h.name = 'Goals'
     ORDER BY h.position DESC, h.rowid DESC LIMIT 1)
WHERE horizon_id IS NULL;

-- 4. The goal row gains horizon_id and kind.
CREATE TABLE goals_new (
    id          TEXT PRIMARY KEY,
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),
    kind        TEXT CHECK (kind IS NULL OR kind IN ('growth', 'maintenance', 'process', 'limit')),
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
INSERT INTO goals_new (id, horizon_id, kind, period, metric_id, direction, starts_on, ends_on,
                       position, created_at, updated_at, deleted_at, version)
SELECT g.id, gh.horizon_id,
       (SELECT m.kind FROM horizon_projects m WHERE m.id = gh.span_id),
       g.period, g.metric_id, g.direction, g.starts_on, g.ends_on, g.position,
       g.created_at, g.updated_at, g.deleted_at, g.version
FROM goals g JOIN goal_home gh ON gh.goal_id = g.id ORDER BY g.rowid;
DROP INDEX goals_active;
DROP TABLE goals;
ALTER TABLE goals_new RENAME TO goals;
CREATE INDEX goals_active ON goals (ends_on, deleted_at);
CREATE INDEX goals_by_horizon ON goals (horizon_id, position);

-- 5. Decisions per goal: an attachment's decision moves to the goals of that
--    horizon that include the attachment's project. An adjust may carry the
--    tiers it applied (target NULL: no tier change).
CREATE TABLE checkpoint_decisions_new (
    review_id  TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    goal_id    TEXT NOT NULL REFERENCES goals (id),
    decision   TEXT NOT NULL CHECK (decision IN ('keep', 'adjust', 'end', 'replace')),
    note       TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    floor      REAL CHECK (floor IS NULL OR floor >= 0),
    target     REAL CHECK (target IS NULL OR target > 0),
    ceiling    REAL,
    PRIMARY KEY (review_id, goal_id),
    CHECK (target IS NOT NULL OR (floor IS NULL AND ceiling IS NULL))
);
INSERT OR IGNORE INTO checkpoint_decisions_new (review_id, goal_id, decision, note)
SELECT d.review_id, g.id, d.decision, d.note
FROM checkpoint_decisions d
JOIN horizon_projects m ON m.id = d.horizon_project_id
JOIN goals g ON g.horizon_id = m.horizon_id
WHERE EXISTS (SELECT 1 FROM goal_project gp
              WHERE gp.goal_id = g.id AND gp.project_id = m.project_id)
ORDER BY d.review_id, m.position, m.joined_on, m.id, g.position, g.id;
DROP TABLE checkpoint_decisions;
ALTER TABLE checkpoint_decisions_new RENAME TO checkpoint_decisions;

-- 6. No more attachments.
DROP INDEX horizon_projects_open;
DROP INDEX horizon_projects_by_project;
DROP TABLE horizon_projects;
DROP TABLE goal_home;
DROP TABLE goal_project;
