-- Many horizons (docs/work/horizon/multi-horizon-fix.md, data-model.md §2, §3, §6).
-- v8 had one global horizon (a clock) with length, interval and outcome on each
-- membership and the checkpoint on each decision. From v9 each horizon has its own
-- name, length, interval and outcome; spans only attach projects; a review holds one
-- checkpoint of one horizon.

-- 1. Horizons. A v8 horizon becomes 'Horizon'. Its live spans' common fixed length
-- and interval move to it; when the spans differ (or any is open-ended) the horizon
-- stays open-ended with the interval of its first span. The first span's outcome
-- becomes the horizon's outcome.
CREATE TABLE horizons_new (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    start_day        TEXT NOT NULL,
    length_days      INTEGER CHECK (length_days IS NULL OR length_days BETWEEN 1 AND 36500),
    checkpoint_every INTEGER NOT NULL DEFAULT 100
                     CHECK (checkpoint_every BETWEEN 7 AND 36500),
    block_days       INTEGER NOT NULL DEFAULT 100 CHECK (block_days BETWEEN 7 AND 365),
    outcome          TEXT CHECK (outcome IS NULL OR length(outcome) BETWEEN 1 AND 200),
    position         INTEGER NOT NULL,
    ended_on         TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT,
    version          INTEGER NOT NULL CHECK (version >= 1),
    CHECK (ended_on IS NULL OR ended_on >= start_day)
);

CREATE TEMP TABLE span_shape AS
SELECT horizon_id,
       COUNT(*) AS spans,
       COUNT(DISTINCT length_days) AS lengths,
       SUM(length_days IS NULL) AS open_spans,
       MIN(length_days) AS length_days,
       COUNT(DISTINCT checkpoint_every) AS intervals,
       MIN(checkpoint_every) AS checkpoint_every
FROM horizon_projects WHERE deleted_at IS NULL GROUP BY horizon_id;

INSERT INTO horizons_new (id, name, start_day, length_days, checkpoint_every, block_days,
                          outcome, position, ended_on, created_at, updated_at, deleted_at,
                          version)
SELECT h.id, 'Horizon', h.start_day,
       CASE WHEN s.spans > 0 AND s.open_spans = 0 AND s.lengths = 1 AND s.intervals = 1
            THEN s.length_days END,
       MIN(36500, MAX(7, COALESCE(
           CASE WHEN s.spans > 0 AND s.open_spans = 0 AND s.lengths = 1 AND s.intervals = 1
                THEN s.checkpoint_every END,
           (SELECT m.checkpoint_every FROM horizon_projects m
            WHERE m.horizon_id = h.id AND m.deleted_at IS NULL
            ORDER BY m.position, m.joined_on, m.id LIMIT 1),
           100))),
       h.block_days,
       (SELECT m.outcome FROM horizon_projects m
        WHERE m.horizon_id = h.id AND m.deleted_at IS NULL AND m.outcome IS NOT NULL
        ORDER BY m.position, m.joined_on, m.id LIMIT 1),
       (SELECT COUNT(*) FROM horizons o WHERE o.created_at < h.created_at
            OR (o.created_at = h.created_at AND o.id < h.id)),
       h.ended_on, h.created_at, h.updated_at, h.deleted_at, h.version
FROM horizons h LEFT JOIN span_shape s ON s.horizon_id = h.id;
DROP TABLE span_shape;

DROP INDEX horizons_active;
DROP TABLE horizons;
ALTER TABLE horizons_new RENAME TO horizons;

-- 2. Spans attach a project to a horizon; a project may be in several horizons.
CREATE TABLE horizon_projects_new (
    id          TEXT PRIMARY KEY,
    horizon_id  TEXT NOT NULL REFERENCES horizons (id),
    project_id  TEXT NOT NULL REFERENCES projects (id),
    kind        TEXT NOT NULL CHECK (kind IN ('growth', 'maintenance', 'process', 'limit')),
    joined_on   TEXT NOT NULL,
    left_on     TEXT,
    position    INTEGER NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    version     INTEGER NOT NULL CHECK (version >= 1),
    CHECK (left_on IS NULL OR left_on >= joined_on)
);
INSERT INTO horizon_projects_new (id, horizon_id, project_id, kind, joined_on, left_on,
                                  position, created_at, updated_at, deleted_at, version)
SELECT id, horizon_id, project_id, kind, joined_on, left_on, position, created_at,
       updated_at, deleted_at, version
FROM horizon_projects;
DROP INDEX horizon_projects_open;
DROP INDEX horizon_projects_by_project;
DROP TABLE horizon_projects;
ALTER TABLE horizon_projects_new RENAME TO horizon_projects;
CREATE UNIQUE INDEX horizon_projects_open ON horizon_projects (horizon_id, project_id)
    WHERE left_on IS NULL AND deleted_at IS NULL;
CREATE INDEX horizon_projects_by_project ON horizon_projects (project_id, joined_on);

-- 3. One review per horizon checkpoint. A v8 review takes the highest checkpoint
-- of its decisions; live reviews that land on the same checkpoint merge into the
-- earliest (the later ones are kept as deleted history). v8 'renew' decisions
-- become 'keep': the renewal already opened its next span.
CREATE TABLE checkpoint_reviews_new (
    id                TEXT PRIMARY KEY,
    horizon_id        TEXT NOT NULL REFERENCES horizons (id),
    checkpoint        INTEGER NOT NULL CHECK (checkpoint >= 1),
    day               TEXT NOT NULL,
    note              TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 5000),
    focus_project_id  TEXT REFERENCES projects (id),
    horizon_decision  TEXT CHECK (horizon_decision IS NULL
                                  OR horizon_decision IN ('renew', 'end')),
    renew_length_days INTEGER CHECK (renew_length_days IS NULL
                                     OR renew_length_days BETWEEN 1 AND 36500),
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT,
    version           INTEGER NOT NULL CHECK (version >= 1)
);

CREATE TEMP TABLE review_checkpoint AS
SELECT r.id, r.horizon_id, r.day, r.created_at, r.deleted_at,
       COALESCE((SELECT MAX(d.checkpoint) FROM checkpoint_decisions d
                 WHERE d.review_id = r.id), 1) AS checkpoint
FROM checkpoint_reviews r;
CREATE TEMP TABLE review_target AS
SELECT c.id,
       COALESCE((SELECT f.id FROM review_checkpoint f
                 WHERE c.deleted_at IS NULL AND f.deleted_at IS NULL
                   AND f.horizon_id = c.horizon_id AND f.checkpoint = c.checkpoint
                 ORDER BY f.day, f.created_at, f.id LIMIT 1), c.id) AS target
FROM review_checkpoint c;

INSERT INTO checkpoint_reviews_new (id, horizon_id, checkpoint, day, note, focus_project_id,
                                    created_at, updated_at, deleted_at, version)
SELECT r.id, r.horizon_id, c.checkpoint, r.day, r.note, r.focus_project_id, r.created_at,
       r.updated_at,
       CASE WHEN t.target = r.id THEN r.deleted_at ELSE r.updated_at END,
       r.version
FROM checkpoint_reviews r
JOIN review_checkpoint c ON c.id = r.id
JOIN review_target t ON t.id = r.id;

CREATE TABLE checkpoint_decisions_new (
    review_id           TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    horizon_project_id  TEXT NOT NULL REFERENCES horizon_projects (id),
    decision            TEXT NOT NULL CHECK (decision IN ('keep', 'adjust', 'end', 'replace')),
    note                TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    PRIMARY KEY (review_id, horizon_project_id)
);
INSERT OR IGNORE INTO checkpoint_decisions_new (review_id, horizon_project_id, decision, note)
SELECT t.target, d.horizon_project_id,
       CASE d.decision WHEN 'renew' THEN 'keep' ELSE d.decision END, d.note
FROM checkpoint_decisions d JOIN review_target t ON t.id = d.review_id
ORDER BY d.review_id = t.target DESC, d.checkpoint DESC;
DROP TABLE review_target;
DROP TABLE review_checkpoint;

DROP INDEX checkpoint_decisions_once;
DROP TABLE checkpoint_decisions;
DROP TABLE checkpoint_reviews;
ALTER TABLE checkpoint_reviews_new RENAME TO checkpoint_reviews;
ALTER TABLE checkpoint_decisions_new RENAME TO checkpoint_decisions;
CREATE UNIQUE INDEX checkpoint_reviews_once ON checkpoint_reviews (horizon_id, checkpoint)
    WHERE deleted_at IS NULL;

-- 4. Excused days are removed (user, 2026-12-03: "there is no excuse"): a day with
-- no work is simply red. The migration backup keeps the old rows.
DROP INDEX excused_days_by_day;
DROP TABLE excused_days;
