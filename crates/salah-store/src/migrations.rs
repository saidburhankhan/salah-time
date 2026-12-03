//! Each migration commits its SQL and version bump in one transaction.

mod backup;
#[cfg(test)]
mod tests;

use crate::{codec::storage_error, user_version};
use chrono::NaiveDate;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use salah_domain::error::Error;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy)]
pub(super) struct Step {
    sql: &'static str,
    foreign_keys_off: bool,
}

pub(super) const STEPS: &[Step] = &[
    Step {
        sql: include_str!("migrations/001_schema.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/002_history.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/003_tracking_ui.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/004_epics_backlog_resources.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/005_goals_reviews_item_tags.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/006_routine_end_day.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/007_project_pauses.sql"),
        foreign_keys_off: false,
    },
    Step {
        sql: include_str!("migrations/008_horizon.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/009_many_horizons.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/010_goal_scopes.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/011_goals_in_horizons.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/012_horizon_projects.sql"),
        foreign_keys_off: true,
    },
    Step {
        sql: include_str!("migrations/013_goal_guards.sql"),
        foreign_keys_off: true,
    },
];

/// v8 allows goals only on routines and one active goal per rule. A v7 goal the new
/// rules reject ends with the period containing the migration day.
const END_REJECTED_V7_GOALS: &str = "UPDATE goals SET version = version + 1,
    ends_on = MAX(starts_on, CASE period WHEN 'day' THEN ?1 ELSE date(?1, 'weekday 0') END)
    WHERE ends_on IS NULL AND deleted_at IS NULL AND (
        item_id IN (SELECT id FROM items WHERE repeat = 'none')
        OR EXISTS (SELECT 1 FROM goals o WHERE o.ends_on IS NULL AND o.deleted_at IS NULL
            AND o.project_id IS goals.project_id AND o.epic_id IS goals.epic_id
            AND o.item_id IS goals.item_id AND o.period = goals.period
            AND o.metric_id IS goals.metric_id
            AND (o.position, o.id) < (goals.position, goals.id)))";

const GOALS_ONE_PER_RULE: &str = "CREATE UNIQUE INDEX goals_one_per_rule ON goals (
    COALESCE(project_id, ''), COALESCE(epic_id, ''), COALESCE(item_id, ''),
    period, COALESCE(metric_id, ''))
    WHERE ends_on IS NULL AND deleted_at IS NULL";

/// v13 guards one live, not-ended goal per horizon, scope set (`scope_key`),
/// period and measure. Of two such goals on one rule, the later created
/// (then the greater id) ends with the period containing ?1, the migration
/// day (or its own first period when it starts later), like v8's
/// END_REJECTED_V7_GOALS.
const END_DUPLICATE_RULE_GOALS: &str = "UPDATE goals SET version = version + 1,
    ends_on = CASE period
        WHEN 'day' THEN MAX(starts_on, ?1)
        WHEN 'week' THEN date(MAX(starts_on, ?1), 'weekday 0')
        ELSE date(MAX(starts_on, ?1), 'start of month', '+1 month', '-1 day') END
    WHERE ends_on IS NULL AND deleted_at IS NULL AND scope_key IS NOT NULL
      AND EXISTS (SELECT 1 FROM goals o WHERE o.ends_on IS NULL AND o.deleted_at IS NULL
            AND o.horizon_id = goals.horizon_id AND o.period = goals.period
            AND o.metric_id IS goals.metric_id AND o.scope_key = goals.scope_key
            AND (o.created_at, o.id) < (goals.created_at, goals.id))";

const GOAL_RULE_INDEX: &str = "CREATE UNIQUE INDEX goals_one_per_rule ON goals (
    horizon_id, period, COALESCE(metric_id, ''), scope_key)
    WHERE ends_on IS NULL AND deleted_at IS NULL AND scope_key IS NOT NULL";

/// v12 back-fills each horizon's projects from the goals it showed them for in
/// v11: its live goals not ended before ?1 (the migration day, or the horizon's
/// last day once ended), each with its latest scope set. An include entry
/// brings its project (an epic's, a routine's); an all-work goal brings every
/// live, non-archived project outside its exclude list. Deleted projects are
/// skipped. By name, joined on the horizon's start day. Goal scopes are not
/// touched: an all-work goal stays all work.
const BACKFILL_HORIZON_PROJECTS: &str = "WITH counted AS (
        SELECT g.id AS goal_id, g.horizon_id FROM goals g JOIN horizons h ON h.id = g.horizon_id
        WHERE g.deleted_at IS NULL
          AND (g.ends_on IS NULL OR g.ends_on >= MIN(COALESCE(h.ended_on, ?1), ?1))),
    latest AS (
        SELECT s.goal_id, s.mode, s.project_id, s.epic_id, s.item_id
        FROM goal_scope s JOIN counted c ON c.goal_id = s.goal_id
        WHERE s.from_day = (SELECT MAX(t.from_day) FROM goal_scope t WHERE t.goal_id = s.goal_id)),
    brought AS (
        SELECT c.horizon_id,
               COALESCE(l.project_id,
                        (SELECT e.project_id FROM epics e WHERE e.id = l.epic_id),
                        (SELECT i.project_id FROM items i WHERE i.id = l.item_id)) AS project_id
        FROM latest l JOIN counted c ON c.goal_id = l.goal_id WHERE l.mode = 'include'
        UNION
        SELECT c.horizon_id, p.id
        FROM counted c JOIN projects p ON p.deleted_at IS NULL AND p.archived = 0
        WHERE NOT EXISTS (SELECT 1 FROM latest l WHERE l.goal_id = c.goal_id
                          AND l.mode IN ('include', 'none'))
          AND NOT EXISTS (SELECT 1 FROM latest l WHERE l.goal_id = c.goal_id
                          AND l.mode = 'exclude' AND l.project_id = p.id))
    INSERT INTO horizon_projects (horizon_id, project_id, position, added_on)
    SELECT b.horizon_id, b.project_id,
           ROW_NUMBER() OVER (PARTITION BY b.horizon_id ORDER BY lower(p.name), p.id) - 1,
           h.start_day
    FROM brought b
    JOIN projects p ON p.id = b.project_id AND p.deleted_at IS NULL
    JOIN horizons h ON h.id = b.horizon_id
    ORDER BY b.horizon_id, lower(p.name), p.id";

#[cfg(test)]
pub(super) fn apply(conn: &mut Connection, path: Option<&Path>) -> Result<(), Error> {
    run(conn, path, STEPS)
}

#[cfg(test)]
fn run(conn: &mut Connection, path: Option<&Path>, steps: &[Step]) -> Result<(), Error> {
    run_with_day(conn, path, steps, &|| Ok(chrono::Utc::now().date_naive()))
}

pub(super) fn run_with_day(
    conn: &mut Connection,
    path: Option<&Path>,
    steps: &[Step],
    day: &dyn Fn() -> Result<NaiveDate, Error>,
) -> Result<(), Error> {
    if recognized_version(conn, steps.len())? == steps.len() {
        return Ok(());
    }
    // SQLite releases its writer lock at commit/rollback. Serialize backup
    // publication and its subsequent prune/discard across that boundary too.
    let _backup_lock = path.map(backup::lock_directory).transpose()?;
    // One snapshot per run, taken inside its first step's transaction; a run
    // from version 0 (a new file) has nothing to keep.
    let snapshot_path = match recognized_version(conn, steps.len())? {
        0 => None,
        _ => path,
    };
    let mut snapshot = None;
    let mut migrated = false;
    let result = loop {
        let version = match recognized_version(conn, steps.len()) {
            Ok(version) => version,
            Err(error) => break Err(error),
        };
        let Some(step) = steps.get(version) else {
            break Ok(());
        };
        if step.foreign_keys_off
            && let Err(error) = conn.pragma_update(None, "foreign_keys", false)
        {
            break Err(storage_error(error));
        }
        let result = step.apply(conn, snapshot_path, version as i64, day, &mut snapshot);
        let restored = if step.foreign_keys_off {
            conn.pragma_update(None, "foreign_keys", true)
                .map_err(storage_error)
        } else {
            Ok(())
        };
        match result.and_then(|applied| restored.map(|()| applied)) {
            Ok(applied) => migrated |= applied,
            Err(error) => break Err(error),
        }
    };
    match snapshot {
        Some(snapshot) => snapshot.finish(result, migrated),
        None => result,
    }
}

/// `(table, rowid, parent, fkid)` per row of `PRAGMA foreign_key_check`.
type Violation = (String, Option<i64>, String, i64);

fn foreign_key_violations(tx: &Transaction<'_>) -> Result<Vec<Violation>, Error> {
    let mut stmt = tx
        .prepare("PRAGMA foreign_key_check")
        .map_err(storage_error)?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(storage_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(storage_error)
}

/// A step fails only on violations it added. A rebuild may renumber rowids
/// and foreign keys, so violations are compared as counts per (table,
/// parent); the ones already there before the step are logged and kept.
fn check_new_violations(before: &[Violation], after: &[Violation], next: i64) -> Result<(), Error> {
    let mut known: HashMap<(&str, &str), usize> = HashMap::new();
    for (table, _, parent, _) in before {
        *known.entry((table, parent)).or_default() += 1;
    }
    for (table, rowid, parent, fkid) in after {
        // A WITHOUT ROWID table reports no rowid.
        let rowid = rowid.map_or_else(|| "none".to_owned(), |id| id.to_string());
        match known.get_mut(&(table.as_str(), parent.as_str())) {
            Some(count) if *count > 0 => {
                *count -= 1;
                eprintln!(
                    "salah: store: migration {next} keeps an earlier foreign key violation \
                     in {table} (rowid {rowid}, parent {parent}, fkid {fkid})"
                );
            }
            _ => {
                return Err(Error::Storage(format!(
                    "store: migration {next} violates a foreign key in {table} \
                     (rowid {rowid}, parent {parent}, fkid {fkid})"
                )));
            }
        }
    }
    Ok(())
}

fn recognized_version(conn: &Connection, latest: usize) -> Result<usize, Error> {
    // Read both facts in one snapshot, including during concurrent first opens.
    let (version, tracking): (i64, bool) = conn
        .query_row(
            "SELECT user_version, EXISTS(SELECT 1 FROM sqlite_schema
         WHERE type='table' AND name='days_written') FROM pragma_user_version",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(storage_error)?;
    if !(0..=latest as i64).contains(&version) {
        return Err(Error::Storage(format!(
            "store: found unsupported schema version {version} (latest supported is {latest}). The file was left untouched."
        )));
    }
    if version > 0 && !tracking {
        return Err(Error::Storage(format!(
            "store: found a pre-tracking or unrecognized schema at version {version} (missing days_written table). The file was left untouched."
        )));
    }
    Ok(version as usize)
}

impl Step {
    /// Runs the step; `Ok(false)` when another migrator already did. The run's
    /// first step takes its snapshot when given a `path`.
    fn apply(
        &self,
        conn: &mut Connection,
        path: Option<&Path>,
        version: i64,
        day: &dyn Fn() -> Result<NaiveDate, Error>,
        snapshot: &mut Option<backup::Snapshot>,
    ) -> Result<bool, Error> {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        if user_version(&tx)? != version {
            // Another migrator advanced the database before BEGIN.
            return Ok(false);
        }
        if let Some(path) = path
            && snapshot.is_none()
        {
            *snapshot = Some(backup::save(path, version)?);
        }
        self.commit(tx, version + 1, day).map(|()| true)
    }

    fn commit(
        &self,
        tx: Transaction<'_>,
        next: i64,
        day: &dyn Fn() -> Result<NaiveDate, Error>,
    ) -> Result<(), Error> {
        let violations_before = if self.foreign_keys_off {
            foreign_key_violations(&tx)?
        } else {
            Vec::new()
        };
        tx.execute_batch(self.sql).map_err(storage_error)?;
        if next == 7
            && tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM projects WHERE archived)",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(storage_error)?
        {
            tx.execute(
                "INSERT INTO project_pauses(project_id,from_day) SELECT id,?1 FROM projects WHERE archived",
                [crate::codec::day(day()?)],
            ).map_err(storage_error)?;
        }
        if next == 12 {
            tx.execute(BACKFILL_HORIZON_PROJECTS, [crate::codec::day(day()?)])
                .map_err(storage_error)?;
        }
        if next == 13 {
            tx.execute(
                &format!("UPDATE goals SET scope_key = {}", crate::goals::SCOPE_KEY),
                [],
            )
            .map_err(storage_error)?;
            tx.execute(END_DUPLICATE_RULE_GOALS, [crate::codec::day(day()?)])
                .map_err(storage_error)?;
            tx.execute_batch(GOAL_RULE_INDEX).map_err(storage_error)?;
        }
        if next == 8 {
            tx.execute(END_REJECTED_V7_GOALS, [crate::codec::day(day()?)])
                .map_err(storage_error)?;
            tx.execute_batch(GOALS_ONE_PER_RULE)
                .map_err(storage_error)?;
        }
        if self.foreign_keys_off {
            check_new_violations(&violations_before, &foreign_key_violations(&tx)?, next)?;
        }
        tx.pragma_update(None, "user_version", next)
            .map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
}
