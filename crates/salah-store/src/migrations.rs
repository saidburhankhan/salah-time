//! Each migration commits its SQL and version bump in one transaction.

mod backup;
#[cfg(test)]
mod tests;

use crate::{codec::storage_error, user_version};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use salah_domain::error::Error;
use std::path::Path;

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
    loop {
        let version = recognized_version(conn, steps.len())?;
        let Some(step) = steps.get(version) else {
            return Ok(());
        };
        if step.foreign_keys_off {
            conn.pragma_update(None, "foreign_keys", false)
                .map_err(storage_error)?;
        }
        let result = step.apply(conn, path, version as i64, day);
        if step.foreign_keys_off {
            conn.pragma_update(None, "foreign_keys", true)
                .map_err(storage_error)?;
        }
        result?;
    }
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
    fn apply(
        &self,
        conn: &mut Connection,
        path: Option<&Path>,
        version: i64,
        day: &dyn Fn() -> Result<NaiveDate, Error>,
    ) -> Result<(), Error> {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        if user_version(&tx)? != version {
            // Another migrator advanced the database before BEGIN.
            return Ok(());
        }
        let snapshot = match path {
            Some(path) if version > 0 => Some(backup::save(path, version)?),
            _ => None,
        };
        let result = self.commit(tx, version + 1, day);
        match snapshot {
            Some(snapshot) => snapshot.finish(result),
            None => result,
        }
    }

    fn commit(
        &self,
        tx: Transaction<'_>,
        next: i64,
        day: &dyn Fn() -> Result<NaiveDate, Error>,
    ) -> Result<(), Error> {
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
        if next == 8 {
            tx.execute(END_REJECTED_V7_GOALS, [crate::codec::day(day()?)])
                .map_err(storage_error)?;
            tx.execute_batch(GOALS_ONE_PER_RULE)
                .map_err(storage_error)?;
        }
        if self.foreign_keys_off
            && let Some((table, rowid, parent, fkid)) = tx
                .query_row("PRAGMA foreign_key_check", [], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })
                .optional()
                .map_err(storage_error)?
        {
            // A WITHOUT ROWID table reports no rowid.
            let rowid = rowid.map_or_else(|| "none".to_owned(), |id| id.to_string());
            return Err(Error::Storage(format!(
                "store: migration {next} violates a foreign key in {table} \
                 (rowid {rowid}, parent {parent}, fkid {fkid})"
            )));
        }
        tx.pragma_update(None, "user_version", next)
            .map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
}
