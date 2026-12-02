//! The horizon, its project memberships, excused days and checkpoint
//! decisions. Both horizon tables log their changes as entity `horizon`.
use crate::{Store, WriteTx, codec};
use chrono::NaiveDate;
use rusqlite::{Row, params};
use salah_domain::{
    error::Error,
    goal::Scope,
    horizon::{
        CheckpointDecision, CheckpointReview, ExcusedDay, Horizon, Membership, OutcomeTest,
        TestValue,
    },
};
use std::collections::BTreeSet;

/// The change-log entity of `horizons` and `horizon_projects` rows.
pub const ENTITY: &str = "horizon";
/// The change-log entity of `excused_days` rows.
pub const EXCUSED_ENTITY: &str = "excused_days";
/// The change-log entity of `checkpoint_reviews` rows (with their decisions).
pub const REVIEW_ENTITY: &str = "checkpoint_reviews";

fn review(row: &Row) -> rusqlite::Result<CheckpointReview> {
    Ok(CheckpointReview {
        id: row.get("id")?,
        horizon_id: row.get("horizon_id")?,
        day: codec::get_day(row, "day")?,
        note: row.get("note")?,
        focus_project_id: row.get("focus_project_id")?,
        created_at: codec::get_timestamp(row, "created_at")?,
        updated_at: codec::get_timestamp(row, "updated_at")?,
        deleted_at: codec::get_optional_timestamp(row, "deleted_at")?,
        version: row.get("version")?,
        decisions: Vec::new(),
    })
}

fn excused_day(row: &Row) -> rusqlite::Result<ExcusedDay> {
    Ok(ExcusedDay {
        id: row.get("id")?,
        day: codec::get_day(row, "day")?,
        reason: codec::get_name(row, "reason")?,
        note: row.get("note")?,
        created_at: codec::get_timestamp(row, "created_at")?,
        updated_at: codec::get_timestamp(row, "updated_at")?,
        deleted_at: codec::get_optional_timestamp(row, "deleted_at")?,
        version: row.get("version")?,
    })
}

fn horizon(row: &Row) -> rusqlite::Result<Horizon> {
    Ok(Horizon {
        id: row.get("id")?,
        start_day: codec::get_day(row, "start_day")?,
        block_days: row.get("block_days")?,
        ended_on: codec::get_optional_day(row, "ended_on")?,
        created_at: codec::get_timestamp(row, "created_at")?,
        updated_at: codec::get_timestamp(row, "updated_at")?,
        deleted_at: codec::get_optional_timestamp(row, "deleted_at")?,
        version: row.get("version")?,
    })
}

fn membership(row: &Row) -> rusqlite::Result<Membership> {
    Ok(Membership {
        id: row.get("id")?,
        horizon_id: row.get("horizon_id")?,
        project_id: row.get("project_id")?,
        kind: codec::get_name(row, "kind")?,
        outcome: row.get("outcome")?,
        joined_on: codec::get_day(row, "joined_on")?,
        length_days: row.get("length_days")?,
        checkpoint_every: row.get("checkpoint_every")?,
        left_on: codec::get_optional_day(row, "left_on")?,
        position: row.get("position")?,
        created_at: codec::get_timestamp(row, "created_at")?,
        updated_at: codec::get_timestamp(row, "updated_at")?,
        deleted_at: codec::get_optional_timestamp(row, "deleted_at")?,
        version: row.get("version")?,
    })
}

impl Store {
    /// The one live horizon that has not ended.
    pub fn active_horizon(&self) -> Result<Option<Horizon>, Error> {
        self.one(
            "SELECT * FROM horizons WHERE ended_on IS NULL AND deleted_at IS NULL",
            [],
            horizon,
        )
    }

    /// Live membership spans of a horizon in position order; with
    /// `include_left`, closed spans too.
    pub fn memberships(
        &self,
        horizon_id: &str,
        include_left: bool,
    ) -> Result<Vec<Membership>, Error> {
        self.all(
            "SELECT * FROM horizon_projects WHERE horizon_id=?1 AND deleted_at IS NULL
             AND (?2 OR left_on IS NULL) ORDER BY position, joined_on, id",
            params![horizon_id, include_left],
            membership,
        )
    }

    pub fn membership(&self, id: &str) -> Result<Option<Membership>, Error> {
        self.one(
            "SELECT * FROM horizon_projects WHERE id=?1",
            [id],
            membership,
        )
    }

    /// The project's open span in the horizon, if any.
    pub fn open_membership(
        &self,
        horizon_id: &str,
        project_id: &str,
    ) -> Result<Option<Membership>, Error> {
        self.one(
            "SELECT * FROM horizon_projects WHERE horizon_id=?1 AND project_id=?2
             AND left_on IS NULL AND deleted_at IS NULL",
            [horizon_id, project_id],
            membership,
        )
    }

    pub fn next_membership_position(&self, horizon_id: &str) -> Result<i64, Error> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(position)+1,0) FROM horizon_projects WHERE horizon_id=?1",
                [horizon_id],
                |r| r.get(0),
            )
            .map_err(codec::storage_error)
    }

    /// Live excused days in `from..=to`.
    pub fn excused_days(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<BTreeSet<NaiveDate>, Error> {
        Ok(self
            .all(
                "SELECT day FROM excused_days WHERE deleted_at IS NULL AND day BETWEEN ?1 AND ?2",
                [codec::day(from), codec::day(to)],
                |r| codec::get_day(r, "day"),
            )?
            .into_iter()
            .collect())
    }

    /// The live excuse of `day`, if any.
    pub fn excused_day(&self, day: NaiveDate) -> Result<Option<ExcusedDay>, Error> {
        self.one(
            "SELECT * FROM excused_days WHERE deleted_at IS NULL AND day=?1",
            [codec::day(day)],
            excused_day,
        )
    }

    /// `(checkpoint, decision)` already recorded for a span, by goal day.
    pub fn checkpoint_decisions(&self, membership_id: &str) -> Result<Vec<(u32, String)>, Error> {
        self.all(
            "SELECT d.checkpoint, d.decision FROM checkpoint_decisions d
             JOIN checkpoint_reviews r ON r.id=d.review_id AND r.deleted_at IS NULL
             WHERE d.horizon_project_id=?1 ORDER BY d.checkpoint",
            [membership_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Live checkpoint reviews of a horizon with their decisions, newest first.
    pub fn checkpoint_reviews(&self, horizon_id: &str) -> Result<Vec<CheckpointReview>, Error> {
        let mut reviews = self.all(
            "SELECT * FROM checkpoint_reviews WHERE horizon_id=?1 AND deleted_at IS NULL
             ORDER BY day DESC, created_at DESC, id DESC",
            [horizon_id],
            review,
        )?;
        for r in &mut reviews {
            r.decisions = self.all(
                "SELECT d.horizon_project_id, d.checkpoint, d.decision, d.note
                 FROM checkpoint_decisions d
                 JOIN horizon_projects m ON m.id=d.horizon_project_id
                 WHERE d.review_id=?1 ORDER BY m.position, m.joined_on, m.id",
                [&r.id],
                |row| {
                    Ok(CheckpointDecision {
                        membership_id: row.get(0)?,
                        checkpoint: row.get(1)?,
                        decision: codec::get_name(row, "decision")?,
                        note: row.get(3)?,
                    })
                },
            )?;
        }
        Ok(reviews)
    }

    /// Finished live sessions in `from..=to` on tasks marked `outcome_test`,
    /// with their metric values, by day; with `project`, only sessions
    /// stored on that project.
    pub fn outcome_tests(
        &self,
        from: NaiveDate,
        to: NaiveDate,
        project: Option<&str>,
    ) -> Result<Vec<OutcomeTest>, Error> {
        let mut tests = self.all(
            "SELECT s.id, s.day, s.item_id, i.title, s.project_id, s.minutes
             FROM sessions s JOIN items i ON i.id=s.item_id
             WHERE i.outcome_test=1 AND s.deleted_at IS NULL
               AND (s.started_at IS NULL OR s.ended_at IS NOT NULL)
               AND s.day BETWEEN ?1 AND ?2 AND (?3 IS NULL OR s.project_id=?3)
             ORDER BY s.day, s.created_at, s.id",
            params![codec::day(from), codec::day(to), project],
            |row| {
                Ok(OutcomeTest {
                    session_id: row.get(0)?,
                    day: codec::get_day(row, "day")?,
                    item_id: row.get(2)?,
                    title: row.get(3)?,
                    project_id: row.get(4)?,
                    minutes: row.get(5)?,
                    values: Vec::new(),
                })
            },
        )?;
        for t in &mut tests {
            t.values = self.all(
                "SELECT v.metric_id, m.name, m.unit, v.value FROM session_values v
                 JOIN metrics m ON m.id=v.metric_id WHERE v.session_id=?1 ORDER BY m.name, v.metric_id",
                [&t.session_id],
                |row| {
                    Ok(TestValue {
                        metric_id: row.get(0)?,
                        name: row.get(1)?,
                        unit: row.get(2)?,
                        value: row.get(3)?,
                    })
                },
            )?;
        }
        Ok(tests)
    }

    /// The project a goal's scope belongs to now: the project itself, the
    /// epic's project or the routine's project. `None` for all work.
    pub fn goal_scope_project(&self, scope: &Scope) -> Result<Option<String>, Error> {
        if let Some(id) = &scope.project_id {
            return Ok(Some(id.clone()));
        }
        let (sql, id) = if let Some(id) = &scope.epic_id {
            ("SELECT project_id FROM epics WHERE id=?1", id)
        } else if let Some(id) = &scope.item_id {
            ("SELECT project_id FROM items WHERE id=?1", id)
        } else {
            return Ok(None);
        };
        Ok(self
            .one(sql, [id], |r| r.get::<_, Option<String>>(0))?
            .flatten())
    }
}

impl WriteTx<'_> {
    /// Inserts or updates an excused day and sets its new version.
    pub fn put_excused_day(&self, x: &mut ExcusedDay) -> Result<(), Error> {
        let (version, op) = self.next_version("excused_days", &x.id, x.deleted_at)?;
        self.execute(
            "INSERT INTO excused_days (id, day, reason, note, created_at, updated_at, deleted_at,
                version) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET reason=excluded.reason, note=excluded.note,
                updated_at=excluded.updated_at, deleted_at=excluded.deleted_at,
                version=excluded.version",
            params![
                x.id,
                codec::day(x.day),
                codec::name(&x.reason),
                x.note,
                codec::timestamp(x.created_at),
                codec::timestamp(x.updated_at),
                x.deleted_at.map(codec::timestamp),
                version
            ],
        )?;
        x.version = self.log_change(EXCUSED_ENTITY, &x.id, op, version)?;
        Ok(())
    }

    /// Inserts a new checkpoint review with its decisions and sets its version.
    pub fn put_checkpoint_review(&self, r: &mut CheckpointReview) -> Result<(), Error> {
        let (version, op) = self.next_version("checkpoint_reviews", &r.id, r.deleted_at)?;
        self.execute(
            "INSERT INTO checkpoint_reviews (id, horizon_id, day, note, focus_project_id,
                created_at, updated_at, deleted_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET note=excluded.note,
                focus_project_id=excluded.focus_project_id, updated_at=excluded.updated_at,
                deleted_at=excluded.deleted_at, version=excluded.version",
            params![
                r.id,
                r.horizon_id,
                codec::day(r.day),
                r.note,
                r.focus_project_id,
                codec::timestamp(r.created_at),
                codec::timestamp(r.updated_at),
                r.deleted_at.map(codec::timestamp),
                version
            ],
        )?;
        self.execute(
            "DELETE FROM checkpoint_decisions WHERE review_id=?1",
            [&r.id],
        )?;
        for d in &r.decisions {
            self.execute(
                "INSERT INTO checkpoint_decisions (review_id, horizon_project_id, checkpoint,
                    decision, note) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    r.id,
                    d.membership_id,
                    d.checkpoint,
                    codec::name(&d.decision),
                    d.note
                ],
            )?;
        }
        r.version = self.log_change(REVIEW_ENTITY, &r.id, op, version)?;
        Ok(())
    }

    /// Inserts or updates the horizon and sets its new version.
    pub fn put_horizon(&self, h: &mut Horizon) -> Result<(), Error> {
        salah_domain::horizon::Horizon::validate_block_days(h.block_days)?;
        let (version, op) = self.next_version("horizons", &h.id, h.deleted_at)?;
        self.execute(
            "INSERT INTO horizons (id, start_day, block_days, ended_on, created_at, updated_at,
                deleted_at, version) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET start_day=excluded.start_day,
                block_days=excluded.block_days, ended_on=excluded.ended_on,
                updated_at=excluded.updated_at, deleted_at=excluded.deleted_at,
                version=excluded.version",
            params![
                h.id,
                codec::day(h.start_day),
                h.block_days,
                h.ended_on.map(codec::day),
                codec::timestamp(h.created_at),
                codec::timestamp(h.updated_at),
                h.deleted_at.map(codec::timestamp),
                version
            ],
        )?;
        h.version = self.log_change(ENTITY, &h.id, op, version)?;
        Ok(())
    }

    /// Inserts or updates a membership span and sets its new version.
    pub fn put_membership(&self, m: &mut Membership) -> Result<(), Error> {
        salah_domain::horizon::validate_length(m.length_days)?;
        salah_domain::horizon::validate_every(m.checkpoint_every)?;
        let (version, op) = self.next_version("horizon_projects", &m.id, m.deleted_at)?;
        self.execute(
            "INSERT INTO horizon_projects (id, horizon_id, project_id, kind, outcome, joined_on,
                length_days, checkpoint_every, left_on, position, created_at, updated_at,
                deleted_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, outcome=excluded.outcome,
                joined_on=excluded.joined_on, length_days=excluded.length_days,
                checkpoint_every=excluded.checkpoint_every, left_on=excluded.left_on,
                position=excluded.position, updated_at=excluded.updated_at,
                deleted_at=excluded.deleted_at, version=excluded.version",
            params![
                m.id,
                m.horizon_id,
                m.project_id,
                codec::name(&m.kind),
                m.outcome,
                codec::day(m.joined_on),
                m.length_days,
                m.checkpoint_every,
                m.left_on.map(codec::day),
                m.position,
                codec::timestamp(m.created_at),
                codec::timestamp(m.updated_at),
                m.deleted_at.map(codec::timestamp),
                version
            ],
        )?;
        m.version = self.log_change(ENTITY, &m.id, op, version)?;
        Ok(())
    }
}
