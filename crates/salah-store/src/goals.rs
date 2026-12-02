use crate::{Store, WriteTx, codec};
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Row, params};
use salah_domain::{
    error::Error,
    goal::{Goal, Scope, Tier},
};
use std::collections::HashMap;

fn goal(row: &Row) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get("id")?,
        scope: Scope {
            project_id: row.get("project_id")?,
            epic_id: row.get("epic_id")?,
            item_id: row.get("item_id")?,
        },
        period: codec::get_name(row, "period")?,
        metric_id: row.get("metric_id")?,
        direction: codec::get_name(row, "direction")?,
        starts_on: codec::get_day(row, "starts_on")?,
        ends_on: codec::get_optional_day(row, "ends_on")?,
        position: row.get("position")?,
        created_at: codec::get_timestamp(row, "created_at")?,
        updated_at: codec::get_timestamp(row, "updated_at")?,
        deleted_at: codec::get_optional_timestamp(row, "deleted_at")?,
        version: row.get("version")?,
        tiers: Vec::new(),
    })
}

fn tier(row: &Row) -> rusqlite::Result<Tier> {
    Ok(Tier {
        from_day: codec::get_day(row, "from_day")?,
        floor: row.get("floor")?,
        target: row.get("target")?,
        ceiling: row.get("ceiling")?,
    })
}

/// Live, finished sessions with their stored assignment. A soft-deleted epic
/// reads as no epic; all-work goals leave out projects excluded from all work.
fn sample_query(scope: &Scope, has_metric: bool) -> (String, Option<&String>) {
    // CROSS JOIN fixes SQLite's outer loop on the matched sessions. Each
    // metric lookup can then use its (session_id, metric_id) primary key.
    let (source, value) = if has_metric {
        (
            "CROSS JOIN session_values v ON v.session_id=s.id AND v.metric_id=?4",
            "v.value",
        )
    } else {
        ("", "COALESCE(s.minutes,0)")
    };
    let (from, owner, id) = if let Some(id) = &scope.project_id {
        ("sessions_by_project_day", "s.project_id=?3", Some(id))
    } else if let Some(id) = &scope.epic_id {
        (
            "sessions_by_epic_day",
            "s.epic_id=?3 AND EXISTS (SELECT 1 FROM epics e WHERE e.id=?3 AND e.deleted_at IS NULL)",
            Some(id),
        )
    } else if let Some(id) = &scope.item_id {
        ("sessions_by_item_day", "s.item_id=?3", Some(id))
    } else {
        (
            "sessions_by_day",
            "?3 IS NULL AND (s.project_id IS NULL OR NOT EXISTS (SELECT 1 FROM projects p
                WHERE p.id=s.project_id AND p.in_all_work=0))",
            None,
        )
    };
    (
        format!(
            "SELECT s.day, {value}, MAX(COALESCE(s.minutes, 1), 1)
             FROM sessions s INDEXED BY {from} {source}
             WHERE s.day BETWEEN ?1 AND ?2 AND {owner}
               AND s.deleted_at IS NULL AND (s.started_at IS NULL OR s.ended_at IS NOT NULL)"
        ),
        id,
    )
}

impl Store {
    fn with_tiers(&self, mut g: Goal) -> Result<Goal, Error> {
        g.tiers = self.all(
            "SELECT * FROM goal_tiers WHERE goal_id=?1 ORDER BY from_day",
            [&g.id],
            tier,
        )?;
        Ok(g)
    }

    fn goals(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Goal>, Error> {
        self.all(sql, args, goal)?
            .into_iter()
            .map(|g| self.with_tiers(g))
            .collect()
    }

    pub fn goal(&self, id: &str) -> Result<Option<Goal>, Error> {
        self.one("SELECT * FROM goals WHERE id=?1", [id], goal)?
            .map(|g| self.with_tiers(g))
            .transpose()
    }

    /// Use the stored name even after an item, epic or project is soft-deleted.
    pub fn goal_scope_label(&self, scope: &Scope) -> Result<Option<String>, Error> {
        let (sql, id) = if let Some(id) = &scope.item_id {
            ("SELECT title FROM items WHERE id=?1", id)
        } else if let Some(id) = &scope.epic_id {
            ("SELECT name FROM epics WHERE id=?1", id)
        } else if let Some(id) = &scope.project_id {
            ("SELECT name FROM projects WHERE id=?1", id)
        } else {
            return Ok(None);
        };
        self.one(sql, [id], |row| row.get(0))
    }

    pub fn goals_at(&self, at: NaiveDate, include_ended: bool) -> Result<Vec<Goal>, Error> {
        self.goals(
            "SELECT * FROM goals WHERE deleted_at IS NULL AND starts_on<=?1
            AND (?2 OR ends_on IS NULL OR ends_on>=?1) ORDER BY position,starts_on,id",
            params![codec::day(at), include_ended],
        )
    }

    pub fn goals_between(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Goal>, Error> {
        self.goals(
            "SELECT * FROM goals WHERE deleted_at IS NULL AND starts_on<=?2
            AND (ends_on IS NULL OR ends_on>=?1) ORDER BY position,starts_on,id",
            params![codec::day(from), codec::day(to)],
        )
    }

    pub fn goals_for_scope(&self, scope: &Scope) -> Result<Vec<Goal>, Error> {
        self.goals(
            "SELECT * FROM goals WHERE deleted_at IS NULL AND ends_on IS NULL AND
            project_id IS ?1 AND epic_id IS ?2 AND item_id IS ?3 ORDER BY position,id",
            params![scope.project_id, scope.epic_id, scope.item_id],
        )
    }

    /// Whether a live goal on the same scope, period and measure still covers
    /// `from` (an active goal, or an ended one whose last period reaches it).
    pub fn goal_rule_taken(&self, g: &Goal, from: NaiveDate) -> Result<bool, Error> {
        Ok(self
            .one(
                "SELECT 1 FROM goals WHERE deleted_at IS NULL AND id<>?1
                AND project_id IS ?2 AND epic_id IS ?3 AND item_id IS ?4
                AND period=?5 AND metric_id IS ?6 AND (ends_on IS NULL OR ends_on>=?7)",
                params![
                    g.id,
                    g.scope.project_id,
                    g.scope.epic_id,
                    g.scope.item_id,
                    codec::name(&g.period),
                    g.metric_id,
                    codec::day(from)
                ],
                |_| Ok(()),
            )?
            .is_some())
    }

    /// The minutes each routine with a day-minutes goal plans on `day`: the
    /// target of the tier in force that day.
    pub fn routine_goal_minutes(&self, day: NaiveDate) -> Result<HashMap<String, f64>, Error> {
        let rows = self.all(
            "SELECT g.item_id, (SELECT t.target FROM goal_tiers t WHERE t.goal_id=g.id
                AND t.from_day<=?1 ORDER BY t.from_day DESC LIMIT 1) AS target
             FROM goals g WHERE g.deleted_at IS NULL AND g.item_id IS NOT NULL
               AND g.period='day' AND g.metric_id IS NULL
               AND g.starts_on<=?1 AND (g.ends_on IS NULL OR g.ends_on>=?1)",
            [codec::day(day)],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?)),
        )?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, target)| Some((id, target?)))
            .collect())
    }

    /// Whether the routine has an active day-minutes goal that plans its minutes.
    pub fn routine_has_minutes_goal(&self, item_id: &str) -> Result<bool, Error> {
        Ok(self
            .one(
                "SELECT 1 FROM goals WHERE deleted_at IS NULL AND ends_on IS NULL
                AND item_id=?1 AND period='day' AND metric_id IS NULL",
                [item_id],
                |_| Ok(()),
            )?
            .is_some())
    }

    /// `(day, value, weight)` of the finished live sessions in a goal's scope,
    /// the same sessions `stats.*` reads, by their stored assignment. Minutes
    /// goals read each session's minutes (ticks count 0); metric goals read only
    /// sessions that recorded the metric, weighted by minutes like stats (a
    /// tick or 0-minute session weighs 1). Work without a project counts only
    /// toward all-work goals.
    pub fn goal_samples(
        &self,
        g: &Goal,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(NaiveDate, f64, f64)>, Error> {
        let (sql, owner) = sample_query(&g.scope, g.metric_id.is_some());
        let mut args = vec![Some(codec::day(from)), Some(codec::day(to)), owner.cloned()];
        if let Some(id) = &g.metric_id {
            args.push(Some(id.clone()));
        }
        self.all(&sql, rusqlite::params_from_iter(args), |r| {
            Ok((codec::get_day(r, "day")?, r.get(1)?, r.get(2)?))
        })
    }

    pub fn next_goal_position(&self) -> Result<i64, Error> {
        self.conn
            .query_row("SELECT COALESCE(MAX(position)+1,0) FROM goals", [], |r| {
                r.get(0)
            })
            .map_err(codec::storage_error)
    }

    fn validate_goal_scope(&self, g: &Goal) -> Result<(), Error> {
        let Scope {
            project_id,
            epic_id,
            item_id,
        } = &g.scope;
        if [project_id, epic_id, item_id]
            .iter()
            .filter(|s| s.is_some())
            .count()
            > 1
        {
            return Err(Error::validation("scope", "choose at most one goal scope"));
        }
        let mut project = project_id.clone();
        let mut selection = None;
        if let Some(id) = item_id {
            let item = self
                .item(id)?
                .filter(|i| i.is_live())
                .ok_or_else(|| Error::NotFound {
                    what: "item",
                    id: id.clone(),
                })?;
            if item.repeat == salah_domain::item::Repeat::None {
                return Err(Error::validation(
                    "item_id",
                    "only a routine carries goals; a one-time task counts toward its project",
                ));
            }
            project = item.project_id;
            selection = item.metric_ids;
        } else if let Some(id) = epic_id {
            project = Some(
                self.epic(id)?
                    .filter(|e| e.deleted_at.is_none())
                    .ok_or_else(|| Error::NotFound {
                        what: "epic",
                        id: id.clone(),
                    })?
                    .project_id,
            );
        } else if let Some(id) = project_id
            && self.project(id)?.is_none_or(|p| p.deleted_at.is_some())
        {
            return Err(Error::NotFound {
                what: "project",
                id: id.clone(),
            });
        }
        if let Some(id) = &g.metric_id {
            let metric = self
                .metric(id)?
                .filter(|m| m.deleted_at.is_none())
                .ok_or_else(|| Error::NotFound {
                    what: "metric",
                    id: id.clone(),
                })?;
            let asked = match (selection, project) {
                (Some(ids), _) => ids.contains(id),
                (_, Some(p)) => self.project_metrics(&p)?.iter().any(|m| m.metric_id == *id),
                _ => metric.builtin,
            };
            if metric.archived || !asked {
                return Err(Error::validation(
                    "metric_id",
                    "scope does not ask this active metric",
                ));
            }
        }
        Ok(())
    }
}

impl WriteTx<'_> {
    /// Inserts a new goal with its first tier.
    pub fn insert_goal(&self, g: &Goal) -> Result<i64, Error> {
        self.validate_goal_scope(g)?;
        if g.period.bounds(g.starts_on)?.0 != g.starts_on {
            return Err(Error::validation(
                "starts_on",
                "goal must start at the period boundary",
            ));
        }
        if g.tiers.first().is_none_or(|t| t.from_day != g.starts_on) {
            return Err(Error::Internal("a goal starts with its first tier".into()));
        }
        if self.goal_rule_taken(g, g.starts_on)? {
            return Err(Error::validation(
                "scope",
                "a goal on this scope, period and measure already covers this period",
            ));
        }
        self.execute(
            "INSERT INTO goals (id, project_id, epic_id, item_id, period, metric_id, direction,
                starts_on, position, created_at, updated_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, 1)",
            params![
                g.id,
                g.scope.project_id,
                g.scope.epic_id,
                g.scope.item_id,
                codec::name(&g.period),
                g.metric_id,
                codec::name(&g.direction),
                codec::day(g.starts_on),
                g.position,
                codec::timestamp(g.created_at)
            ],
        )?;
        for t in &g.tiers {
            self.write_tier(g, t)?;
        }
        self.log_change("goals", &g.id, "insert", 1)
    }

    fn write_tier(&self, g: &Goal, t: &Tier) -> Result<(), Error> {
        t.validate(g.direction)?;
        if g.period.bounds(t.from_day)?.0 != t.from_day || t.from_day < g.starts_on {
            return Err(Error::validation(
                "from_day",
                "a tier starts on the first day of one of the goal's periods",
            ));
        }
        self.execute(
            "INSERT INTO goal_tiers (goal_id, from_day, floor, target, ceiling)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (goal_id, from_day) DO UPDATE SET
                 floor = excluded.floor, target = excluded.target, ceiling = excluded.ceiling",
            params![g.id, codec::day(t.from_day), t.floor, t.target, t.ceiling],
        )
    }

    /// Writes (or replaces) the tier of the period starting `t.from_day` and
    /// bumps the goal's version so `changed.goals` carries the edit.
    pub fn put_goal_tier(&self, g: &Goal, t: &Tier, now: DateTime<Utc>) -> Result<i64, Error> {
        self.write_tier(g, t)?;
        let (version, op) = self.next_version("goals", &g.id, g.deleted_at)?;
        self.execute(
            "UPDATE goals SET updated_at=?2, version=?3 WHERE id=?1",
            params![g.id, codec::timestamp(now), version],
        )?;
        self.log_change("goals", &g.id, op, version)
    }

    /// Closing a goal only changes its end/deletion and sync fields.
    pub fn close_goal(&self, g: &Goal) -> Result<i64, Error> {
        if let Some(end) = g.ends_on
            && (g.period.bounds(end)?.1 != end || end < g.starts_on)
        {
            return Err(Error::validation(
                "ends_on",
                "goal must end at a valid period boundary",
            ));
        }
        let (version, op) = self.next_version("goals", &g.id, g.deleted_at)?;
        self.execute(
            "UPDATE goals SET ends_on=?2,deleted_at=?3,updated_at=?4,version=?5 WHERE id=?1",
            params![
                g.id,
                g.ends_on.map(codec::day),
                g.deleted_at.map(codec::timestamp),
                codec::timestamp(g.updated_at),
                version
            ],
        )?;
        self.log_change("goals", &g.id, op, version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_queries_drive_one_session_index_per_scope_and_probe_values_after_it() {
        let store = Store::open_in_memory().unwrap();
        for (scope, index) in [
            (Scope::default(), "sessions_by_day"),
            (
                Scope {
                    item_id: Some("task".into()),
                    ..Default::default()
                },
                "sessions_by_item_day",
            ),
            (
                Scope {
                    project_id: Some("project".into()),
                    ..Default::default()
                },
                "sessions_by_project_day",
            ),
            (
                Scope {
                    epic_id: Some("epic".into()),
                    ..Default::default()
                },
                "sessions_by_epic_day",
            ),
        ] {
            let (sql, owner) = sample_query(&scope, true);
            let plan = store
                .all(
                    &format!("EXPLAIN QUERY PLAN {sql}"),
                    params!["2031-05-12", "2031-05-18", owner, "focus"],
                    |r| r.get::<_, String>(3),
                )
                .unwrap();
            let searches: Vec<_> = plan
                .iter()
                .enumerate()
                .filter(|(_, step)| step.starts_with("SEARCH s "))
                .collect();
            let probes: Vec<_> = plan
                .iter()
                .enumerate()
                .filter(|(_, step)| step.contains("session_id=? AND metric_id=?"))
                .collect();
            assert_eq!(searches.len(), 1, "{plan:?}");
            assert_eq!(probes.len(), 1, "{plan:?}");
            let (outer, step) = searches[0];
            assert!(
                step.contains(index) && step.contains("day>?") && step.contains("day<?"),
                "{plan:?}"
            );
            assert!(outer < probes[0].0, "{plan:?}");
            assert!(
                !plan.iter().any(|p| p.contains("session_values_by_metric")),
                "{plan:?}"
            );
        }
    }
}
