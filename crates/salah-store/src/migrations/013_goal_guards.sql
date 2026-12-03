-- Schema v13: database guards behind the domain checks (review findings 6 and 14).
-- Domain validation stays the primary check; these only stop a write that
-- slipped past it.

-- 1. goals.scope_key: the canonical key of a goal's latest scope set, kept by
--    store code (SCOPE_KEY in goals.rs). After this file the runner back-fills
--    it with that same expression, ends the newer of two live goals on one
--    rule and creates goals_one_per_rule (END_DUPLICATE_RULE_GOALS and
--    GOAL_RULE_INDEX in migrations.rs).
ALTER TABLE goals ADD COLUMN scope_key TEXT;

-- 2. An at_most goal has no floor (Tier::validate). A tier row does not know
--    its goal's direction, so a trigger checks it. Earlier rows cannot have
--    one (the domain rejects it); any left is cleared, since at_most states
--    never read a floor.
UPDATE goal_tiers SET floor = NULL
WHERE floor IS NOT NULL AND goal_id IN (SELECT id FROM goals WHERE direction = 'at_most');
CREATE TRIGGER goal_tiers_at_most_no_floor_insert BEFORE INSERT ON goal_tiers
WHEN NEW.floor IS NOT NULL
 AND (SELECT direction FROM goals WHERE id = NEW.goal_id) = 'at_most'
BEGIN
    SELECT RAISE(ABORT, 'an at_most goal has no floor');
END;
CREATE TRIGGER goal_tiers_at_most_no_floor_update BEFORE UPDATE OF goal_id, floor ON goal_tiers
WHEN NEW.floor IS NOT NULL
 AND (SELECT direction FROM goals WHERE id = NEW.goal_id) = 'at_most'
BEGIN
    SELECT RAISE(ABORT, 'an at_most goal has no floor');
END;

-- 3. Decision tiers keep floor <= target <= ceiling, like goal_tiers. A floor
--    or ceiling on the wrong side of its target (none expected) is dropped.
CREATE TABLE checkpoint_decisions_new (
    review_id  TEXT NOT NULL REFERENCES checkpoint_reviews (id) ON DELETE CASCADE,
    goal_id    TEXT NOT NULL REFERENCES goals (id),
    decision   TEXT NOT NULL CHECK (decision IN ('keep', 'adjust', 'end', 'replace')),
    note       TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 500),
    floor      REAL CHECK (floor IS NULL OR floor >= 0),
    target     REAL CHECK (target IS NULL OR target > 0),
    ceiling    REAL,
    PRIMARY KEY (review_id, goal_id),
    CHECK (target IS NOT NULL OR (floor IS NULL AND ceiling IS NULL)),
    CHECK (floor IS NULL OR floor <= target),
    CHECK (ceiling IS NULL OR ceiling >= target)
);
INSERT INTO checkpoint_decisions_new (review_id, goal_id, decision, note, floor, target, ceiling)
SELECT review_id, goal_id, decision, note,
       CASE WHEN floor <= target THEN floor END, target,
       CASE WHEN ceiling >= target THEN ceiling END
FROM checkpoint_decisions ORDER BY rowid;
DROP TABLE checkpoint_decisions;
ALTER TABLE checkpoint_decisions_new RENAME TO checkpoint_decisions;

-- 4. A horizon name is not blank (core trims it). A blank one (none expected)
--    becomes 'Horizon'.
CREATE TABLE horizons_new (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80
                     AND trim(name, ' ' || char(9, 10, 11, 12, 13)) <> ''),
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
INSERT INTO horizons_new (id, name, start_day, length_days, checkpoint_every, block_days,
                          outcome, position, ended_on, created_at, updated_at, deleted_at,
                          version)
SELECT id,
       CASE WHEN trim(name, ' ' || char(9, 10, 11, 12, 13)) = '' THEN 'Horizon' ELSE name END,
       start_day, length_days, checkpoint_every, block_days, outcome, position, ended_on,
       created_at, updated_at, deleted_at, version
FROM horizons ORDER BY rowid;
DROP TABLE horizons;
ALTER TABLE horizons_new RENAME TO horizons;
