use crate::{Store, WriteTx, codec, reports::FINISHED_LIVE};
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Row, params};
use salah_domain::{
    error::Error,
    goal::{
        Assignment, Goal, Period, Scope, ScopeRow, ScopeView, Target, TargetKind, TargetView, Tier,
        tier_for,
    },
};
use std::collections::HashMap;

fn goal(row: &Row) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get("id")?,
        horizon_id: row.get("horizon_id")?,
        kind: codec::get_optional_name(row, "kind")?,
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
        scopes: Vec::new(),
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

/// One `goal_scope` row: its day, mode and target (none for the `all` marker).
fn scope_row(row: &Row) -> rusqlite::Result<(NaiveDate, String, Option<Target>)> {
    let target = if let Some(id) = row.get::<_, Option<String>>("project_id")? {
        Some(Target::project(id))
    } else if let Some(id) = row.get::<_, Option<String>>("epic_id")? {
        Some(Target::epic(id))
    } else {
        row.get::<_, Option<String>>("item_id")?
            .map(Target::routine)
    };
    Ok((codec::get_day(row, "from_day")?, row.get("mode")?, target))
}

/// `(column, kind)` for a target's column in `sessions` and `goal_scope`.
fn column(kind: TargetKind) -> &'static str {
    match kind {
        TargetKind::Project => "project_id",
        TargetKind::Epic => "epic_id",
        TargetKind::Routine => "item_id",
    }
}

/// Binds `value` as the next positional parameter and returns its placeholder.
fn bind(args: &mut Vec<String>, value: &str) -> String {
    args.push(value.to_owned());
    format!("?{}", args.len())
}

/// SQL true when the session matches any of `targets` (NULL when it matches
/// none for lack of an id; `negated` wraps it to compare as false). A
/// soft-deleted epic matches nothing.
fn matches(targets: &[Target], args: &mut Vec<String>, negated: bool) -> String {
    let mut parts = Vec::new();
    for kind in [TargetKind::Project, TargetKind::Epic, TargetKind::Routine] {
        let ids: Vec<String> = targets
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| bind(args, &t.id))
            .collect();
        if ids.is_empty() {
            continue;
        }
        let col = column(kind);
        let list = if ids.len() == 1 {
            format!("s.{col}={}", ids[0])
        } else {
            format!("s.{col} IN ({})", ids.join(","))
        };
        parts.push(if kind == TargetKind::Epic {
            format!(
                "({list} AND EXISTS (SELECT 1 FROM epics e WHERE e.id=s.epic_id AND e.deleted_at IS NULL))"
            )
        } else {
            list
        });
    }
    match (parts.as_slice(), negated) {
        ([], _) => "0".into(),
        ([one], false) => one.clone(),
        (_, false) => format!("({})", parts.join(" OR ")),
        (_, true) => format!("COALESCE({}, 0)", parts.join(" OR ")),
    }
}

/// Live, finished sessions ([`FINISHED_LIVE`], as reports read them) whose
/// stored assignment SQL pre-matches to `scope`, with that assignment (the
/// epic only while live) for [`Scope::counts`] to decide. Parameters: ?1 from,
/// ?2 to, ?3 the metric (if any), then the targets.
fn sample_query(scope: &Scope, metric: Option<&str>) -> (String, Vec<String>) {
    let mut args = vec![String::new(), String::new()];
    // CROSS JOIN fixes SQLite's outer loop on the matched sessions. Each
    // metric lookup can then use its (session_id, metric_id) primary key.
    let (source, value) = match metric {
        Some(id) => (
            format!(
                "CROSS JOIN session_values v ON v.session_id=s.id AND v.metric_id={}",
                bind(&mut args, id)
            ),
            "v.value",
        ),
        None => (String::new(), "COALESCE(s.minutes,0)"),
    };
    // A single include drives its own session index.
    let index = match scope.single().map(|t| t.kind) {
        Some(TargetKind::Project) => "sessions_by_project_day",
        Some(TargetKind::Epic) => "sessions_by_epic_day",
        Some(TargetKind::Routine) => "sessions_by_item_day",
        None => "sessions_by_day",
    };
    let mut owner = String::new();
    if scope.none {
        owner.push_str(" AND 0");
    } else if !scope.all_work() {
        owner.push_str(&format!(
            " AND {}",
            matches(&scope.include, &mut args, false)
        ));
    }
    if !scope.exclude.is_empty() {
        owner.push_str(&format!(
            " AND NOT {}",
            matches(&scope.exclude, &mut args, true)
        ));
    }
    (
        format!(
            "SELECT s.day, {value}, MAX(COALESCE(s.minutes, 1), 1), s.project_id,
                    (SELECT e.id FROM epics e WHERE e.id=s.epic_id AND e.deleted_at IS NULL),
                    s.item_id
             FROM sessions s INDEXED BY {index} {source}
             WHERE s.day BETWEEN ?1 AND ?2{owner} AND {FINISHED_LIVE}"
        ),
        args,
    )
}

/// One pre-matched goal sample with the session's stored assignment.
#[derive(Debug)]
struct Sample {
    day: NaiveDate,
    value: f64,
    weight: f64,
    project_id: Option<String>,
    epic_id: Option<String>,
    item_id: Option<String>,
}

impl Sample {
    fn assignment(&self) -> Assignment<'_> {
        Assignment {
            project_id: self.project_id.as_deref(),
            epic_id: self.epic_id.as_deref(),
            item_id: self.item_id.as_deref(),
        }
    }
}

impl Store {
    fn with_tiers(&self, mut g: Goal) -> Result<Goal, Error> {
        g.tiers = self.all(
            "SELECT * FROM goal_tiers WHERE goal_id=?1 ORDER BY from_day",
            [&g.id],
            tier,
        )?;
        let rows = self.all(
            "SELECT * FROM goal_scope WHERE goal_id=?1 ORDER BY from_day, rowid",
            [&g.id],
            scope_row,
        )?;
        let mut sets: Vec<(NaiveDate, Vec<Target>, Vec<Target>, bool)> = Vec::new();
        for (day, mode, target) in rows {
            if sets.last().is_none_or(|(d, _, _, _)| *d != day) {
                sets.push((day, Vec::new(), Vec::new(), false));
            }
            let (_, include, exclude, none) = sets.last_mut().expect("pushed");
            match (mode.as_str(), target) {
                ("include", Some(t)) => include.push(t),
                ("exclude", Some(t)) => exclude.push(t),
                ("none", _) => *none = true,
                _ => {}
            }
        }
        g.scopes = sets
            .into_iter()
            .map(|(from_day, include, exclude, none)| {
                Ok(ScopeRow {
                    from_day,
                    scope: if none {
                        Scope::nothing()
                    } else {
                        Scope::new(include, exclude)?
                    },
                })
            })
            .collect::<Result<_, Error>>()?;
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

    /// The stored name, even after the item, epic or project is soft-deleted.
    pub fn goal_target_label(&self, target: &Target) -> Result<Option<String>, Error> {
        let sql = match target.kind {
            TargetKind::Routine => "SELECT title FROM items WHERE id=?1",
            TargetKind::Epic => "SELECT name FROM epics WHERE id=?1",
            TargetKind::Project => "SELECT name FROM projects WHERE id=?1",
        };
        self.one(sql, [&target.id], |row| row.get(0))
    }

    /// The scope with each target's label and current project.
    pub fn goal_scope_view(&self, scope: &Scope) -> Result<ScopeView, Error> {
        // Projects, then epics, then routines, each by label.
        let view = |targets: &[Target]| -> Result<Vec<TargetView>, Error> {
            let mut views = targets
                .iter()
                .map(|t| {
                    Ok(TargetView {
                        kind: t.kind,
                        id: t.id.clone(),
                        label: self.goal_target_label(t)?.unwrap_or_default(),
                        project_id: self.goal_scope_project(t)?,
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?;
            views.sort_by(|a, b| (a.kind, &a.label, &a.id).cmp(&(b.kind, &b.label, &b.id)));
            Ok(views)
        };
        let include = view(&scope.include)?;
        let mut projects: Vec<&str> = include
            .iter()
            .filter_map(|t| t.project_id.as_deref())
            .collect();
        projects.sort_unstable();
        projects.dedup();
        Ok(ScopeView {
            shared: projects.len() > 1,
            include,
            exclude: view(&scope.exclude)?,
            all_work: scope.all_work(),
            none: scope.none,
        })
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

    fn active_goals(&self) -> Result<Vec<Goal>, Error> {
        self.goals(
            "SELECT * FROM goals WHERE deleted_at IS NULL AND ends_on IS NULL ORDER BY position,id",
            [],
        )
    }

    /// Active goals whose current scope counts exactly `target` (and nothing
    /// else): those end when the target is removed.
    pub fn goals_for_target(&self, target: &Target) -> Result<Vec<Goal>, Error> {
        Ok(self
            .active_goals()?
            .into_iter()
            .filter(|g| g.current_scope().single() == Some(target))
            .collect())
    }

    /// Live goals of a horizon in position order; with `include_ended`, ended
    /// ones too.
    pub fn horizon_goals(&self, horizon_id: &str, include_ended: bool) -> Result<Vec<Goal>, Error> {
        self.goals(
            "SELECT * FROM goals WHERE horizon_id=?1 AND deleted_at IS NULL
             AND (?2 OR ends_on IS NULL) ORDER BY position,starts_on,id",
            params![horizon_id, include_ended],
        )
    }

    /// The number of live goals (ended ones included) of a horizon.
    pub fn horizon_goal_count(&self, horizon_id: &str) -> Result<i64, Error> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM goals WHERE horizon_id=?1 AND deleted_at IS NULL",
                [horizon_id],
                |r| r.get(0),
            )
            .map_err(codec::storage_error)
    }

    /// Whether another live goal of the same horizon with the same scope set,
    /// period and measure still covers `from` (an active goal, or an ended one
    /// whose last period reaches it), comparing its scope in force on `from`.
    /// Empty Counts never take a rule.
    pub fn goal_rule_taken(&self, g: &Goal, scope: &Scope, from: NaiveDate) -> Result<bool, Error> {
        if scope.none {
            return Ok(false);
        }
        Ok(self
            .goals(
                "SELECT * FROM goals WHERE deleted_at IS NULL AND id<>?1 AND horizon_id=?5
                AND period=?2 AND metric_id IS ?3 AND (ends_on IS NULL OR ends_on>=?4)",
                params![
                    g.id,
                    codec::name(&g.period),
                    g.metric_id,
                    codec::day(from),
                    g.horizon_id
                ],
            )?
            .iter()
            .any(|o| o.scope_at(from.max(o.starts_on)) == *scope))
    }

    /// The minutes each routine with a day-minutes goal plans on `day`: the
    /// target of the tier in force that day. Only a goal whose scope that day
    /// counts exactly one routine plans it.
    pub fn routine_goal_minutes(&self, day: NaiveDate) -> Result<HashMap<String, f64>, Error> {
        let mut out = HashMap::new();
        for g in self.goals_at(day, false)? {
            if g.period != Period::Day || g.metric_id.is_some() {
                continue;
            }
            if let (Some(id), Some(t)) = (g.scope_at(day).routine(), tier_for(&g.tiers, day)) {
                out.insert(id.to_owned(), t.target);
            }
        }
        Ok(out)
    }

    /// Whether the routine has an active day-minutes goal that plans its minutes.
    pub fn routine_has_minutes_goal(&self, item_id: &str) -> Result<bool, Error> {
        Ok(self.active_goals()?.iter().any(|g| {
            g.period == Period::Day
                && g.metric_id.is_none()
                && g.current_scope().routine() == Some(item_id)
        }))
    }

    /// `(day, value, weight)` of the finished live sessions in `scope`, the
    /// same sessions `stats.*` reads, by their stored assignment. Minutes
    /// goals read each session's minutes (ticks count 0); metric goals read
    /// only sessions that recorded the metric, weighted by minutes like stats
    /// (a tick or 0-minute session weighs 1). Work without a project counts
    /// only toward all-work goals.
    pub fn goal_samples(
        &self,
        g: &Goal,
        scope: &Scope,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(NaiveDate, f64, f64)>, Error> {
        self.scope_samples(scope, g.metric_id.as_deref(), from, to)
    }

    fn scope_samples(
        &self,
        scope: &Scope,
        metric: Option<&str>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(NaiveDate, f64, f64)>, Error> {
        Ok(self
            .prematched_samples(scope, metric, from, to)?
            .into_iter()
            .filter(|s| scope.counts(s.assignment()))
            .map(|s| (s.day, s.value, s.weight))
            .collect())
    }

    /// The SQL pre-filter of [`Store::goal_samples`], before the domain
    /// matcher decides.
    fn prematched_samples(
        &self,
        scope: &Scope,
        metric: Option<&str>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Sample>, Error> {
        let (sql, mut args) = sample_query(scope, metric);
        args[0] = codec::day(from);
        args[1] = codec::day(to);
        self.all(&sql, rusqlite::params_from_iter(args), |r| {
            Ok(Sample {
                day: codec::get_day(r, "day")?,
                value: r.get(1)?,
                weight: r.get(2)?,
                project_id: r.get(3)?,
                epic_id: r.get(4)?,
                item_id: r.get(5)?,
            })
        })
    }

    pub fn next_goal_position(&self) -> Result<i64, Error> {
        self.conn
            .query_row("SELECT COALESCE(MAX(position)+1,0) FROM goals", [], |r| {
                r.get(0)
            })
            .map_err(codec::storage_error)
    }

    /// Projects whose `in_all_work` is off: a new all-work goal excludes them
    /// unless it is given its own list.
    pub fn default_goal_excludes(&self) -> Result<Vec<Target>, Error> {
        Ok(self
            .all(
                "SELECT id FROM projects WHERE in_all_work=0 AND deleted_at IS NULL ORDER BY id",
                [],
                |r| r.get::<_, String>(0),
            )?
            .into_iter()
            .map(Target::project)
            .collect())
    }

    /// Each target must exist; a target new to the goal (not in `kept`) must
    /// be live, and a routine target must be a routine. A metric must be
    /// active and asked by every include target (a built-in for all work).
    pub fn validate_goal_scope(
        &self,
        scope: &Scope,
        kept: &Scope,
        metric_id: Option<&str>,
    ) -> Result<(), Error> {
        if scope.none {
            return Ok(());
        }
        let mut asks: Vec<(Option<Vec<String>>, Option<String>)> = Vec::new();
        for (target, include) in scope
            .include
            .iter()
            .map(|t| (t, true))
            .chain(scope.exclude.iter().map(|t| (t, false)))
        {
            let new = !kept.include.contains(target) && !kept.exclude.contains(target);
            let missing = || Error::NotFound {
                what: match target.kind {
                    TargetKind::Project => "project",
                    TargetKind::Epic => "epic",
                    TargetKind::Routine => "item",
                },
                id: target.id.clone(),
            };
            let (selection, project) = match target.kind {
                TargetKind::Routine => {
                    let item = self
                        .item(&target.id)?
                        .filter(|i| i.is_live() || !new)
                        .ok_or_else(missing)?;
                    if new && item.repeat == salah_domain::item::Repeat::None {
                        return Err(Error::validation(
                            "item_id",
                            "only a routine carries goals; a one-time task counts toward its project",
                        ));
                    }
                    (item.metric_ids, item.project_id)
                }
                TargetKind::Epic => {
                    let epic = self
                        .epic(&target.id)?
                        .filter(|e| e.deleted_at.is_none() || !new)
                        .ok_or_else(missing)?;
                    (None, Some(epic.project_id))
                }
                TargetKind::Project => {
                    self.project(&target.id)?
                        .filter(|p| p.deleted_at.is_none() || !new)
                        .ok_or_else(missing)?;
                    (None, Some(target.id.clone()))
                }
            };
            if include {
                asks.push((selection, project));
            }
        }
        let Some(id) = metric_id else {
            return Ok(());
        };
        let metric = self
            .metric(id)?
            .filter(|m| m.deleted_at.is_none())
            .ok_or_else(|| Error::NotFound {
                what: "metric",
                id: id.to_owned(),
            })?;
        let mut asked = !metric.archived;
        if asks.is_empty() {
            asked &= metric.builtin;
        }
        for (selection, project) in asks {
            asked &= match (selection, project) {
                (Some(ids), _) => ids.iter().any(|m| m == id),
                (_, Some(p)) => self.project_metrics(&p)?.iter().any(|m| m.metric_id == id),
                _ => metric.builtin,
            };
        }
        if !asked {
            return Err(Error::validation(
                "metric_id",
                "scope does not ask this active metric",
            ));
        }
        Ok(())
    }
}

/// The canonical key of a goal's latest scope set, for `goals.scope_key`
/// (correlated with `goals.id`): its `include:`/`exclude:` entries, each
/// `project:`, `epic:` or `routine:` and the id, in a fixed order, joined by
/// one space; `all` for all work with nothing excluded; NULL for empty
/// Counts, which take no rule. With `goals_one_per_rule` (migration 013) it
/// guards one live, not-ended goal per horizon, scope set, period and measure.
pub(crate) const SCOPE_KEY: &str = "(
    SELECT CASE WHEN MAX(s.mode = 'none') THEN NULL ELSE COALESCE(group_concat(
        CASE WHEN s.mode IN ('include', 'exclude') THEN s.mode || ':' || CASE
            WHEN s.project_id IS NOT NULL THEN 'project:' || s.project_id
            WHEN s.epic_id IS NOT NULL THEN 'epic:' || s.epic_id
            ELSE 'routine:' || s.item_id END END, ' '
        ORDER BY s.mode, s.project_id, s.epic_id, s.item_id), 'all') END
    FROM goal_scope s
    WHERE s.goal_id = goals.id
      AND s.from_day = (SELECT MAX(t.from_day) FROM goal_scope t WHERE t.goal_id = goals.id))";

impl WriteTx<'_> {
    /// Inserts a new goal with its first tier and scope.
    pub fn insert_goal(&self, g: &Goal) -> Result<i64, Error> {
        let scope = g.current_scope();
        self.validate_goal_scope(&scope, &Scope::default(), g.metric_id.as_deref())?;
        if g.period.bounds(g.starts_on)?.0 != g.starts_on {
            return Err(Error::validation(
                "starts_on",
                "goal must start at the period boundary",
            ));
        }
        if g.tiers.first().is_none_or(|t| t.from_day != g.starts_on) {
            return Err(Error::Internal("a goal starts with its first tier".into()));
        }
        if g.scopes.iter().any(|r| r.from_day != g.starts_on) {
            return Err(Error::Internal("a goal starts with its first scope".into()));
        }
        if self.goal_rule_taken(g, &scope, g.starts_on)? {
            return Err(Error::validation(
                "scope",
                "a goal of this horizon on this scope, period and measure already covers this period",
            ));
        }
        self.execute(
            "INSERT INTO goals (id, horizon_id, kind, period, metric_id, direction, starts_on,
                position, created_at, updated_at, version)
             VALUES (?1, ?8, ?9, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 1)",
            params![
                g.id,
                codec::name(&g.period),
                g.metric_id,
                codec::name(&g.direction),
                codec::day(g.starts_on),
                g.position,
                codec::timestamp(g.created_at),
                g.horizon_id,
                g.kind.as_ref().map(codec::name)
            ],
        )?;
        for t in &g.tiers {
            self.write_tier(g, t)?;
        }
        for r in &g.scopes {
            self.write_scope(g, r)?;
        }
        self.refresh_scope_key(&g.id, false)?;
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

    /// Replaces the scope set of the period starting `r.from_day`. A set equal
    /// to the one in force before it writes no rows; an empty set after a
    /// non-empty one writes the `all` marker.
    fn write_scope(&self, g: &Goal, r: &ScopeRow) -> Result<(), Error> {
        if g.period.bounds(r.from_day)?.0 != r.from_day || r.from_day < g.starts_on {
            return Err(Error::validation(
                "from_day",
                "a scope starts on the first day of one of the goal's periods",
            ));
        }
        let day = codec::day(r.from_day);
        self.execute(
            "DELETE FROM goal_scope WHERE goal_id=?1 AND from_day=?2",
            params![g.id, day],
        )?;
        let earlier: Vec<ScopeRow> = g
            .scopes
            .iter()
            .filter(|e| e.from_day < r.from_day)
            .cloned()
            .collect();
        let before = salah_domain::goal::scope_for(&earlier, r.from_day);
        if before == r.scope {
            return Ok(());
        }
        if r.scope == Scope::default() {
            return self.execute(
                "INSERT INTO goal_scope (goal_id, from_day, mode) VALUES (?1, ?2, 'all')",
                params![g.id, day],
            );
        }
        if r.scope.none {
            return self.execute(
                "INSERT INTO goal_scope (goal_id, from_day, mode) VALUES (?1, ?2, 'none')",
                params![g.id, day],
            );
        }
        for (mode, targets) in [("include", &r.scope.include), ("exclude", &r.scope.exclude)] {
            for t in targets {
                self.execute(
                    &format!(
                        "INSERT INTO goal_scope (goal_id, from_day, mode, {})
                         VALUES (?1, ?2, ?3, ?4)",
                        column(t.kind)
                    ),
                    params![g.id, day, mode, t.id],
                )?;
            }
        }
        Ok(())
    }

    /// Writes (or replaces) the tier and/or scope of the period starting on
    /// their `from_day`, stores `g.kind` and bumps the goal's version so
    /// `changed.goals` carries the edit. A scope change must keep the rule
    /// unique within the horizon.
    pub fn edit_goal(
        &self,
        g: &Goal,
        tier: Option<&Tier>,
        scope: Option<&ScopeRow>,
        now: DateTime<Utc>,
    ) -> Result<i64, Error> {
        if let Some(t) = tier {
            self.write_tier(g, t)?;
        }
        if let Some(r) = scope {
            self.validate_goal_scope(&r.scope, &g.current_scope(), g.metric_id.as_deref())?;
            if self.goal_rule_taken(g, &r.scope, r.from_day)? {
                return Err(Error::validation(
                    "scope",
                    "a goal of this horizon on this scope, period and measure already covers this period",
                ));
            }
            self.write_scope(g, r)?;
            self.refresh_scope_key(&g.id, false)?;
        }
        self.bump_goal(g, now)
    }

    /// Narrows a goal's scope from `r.from_day` after a project left its
    /// horizon: the targets kept were already counted, so no new-target or
    /// rule check applies (two goals may briefly share a rule).
    pub fn narrow_goal_scope(
        &self,
        g: &Goal,
        r: &ScopeRow,
        now: DateTime<Utc>,
    ) -> Result<i64, Error> {
        self.write_scope(g, r)?;
        self.refresh_scope_key(&g.id, true)?;
        self.bump_goal(g, now)
    }

    /// Stores the goal's `scope_key`. With `shared`, a key another live,
    /// not-ended goal of the rule already holds is left NULL: the core lets a
    /// narrowed goal share a rule, and the guard then skips it.
    fn refresh_scope_key(&self, goal_id: &str, shared: bool) -> Result<(), Error> {
        let key = if shared {
            format!(
                "CASE WHEN EXISTS (SELECT 1 FROM goals o WHERE o.id <> goals.id
                    AND o.horizon_id = goals.horizon_id AND o.period = goals.period
                    AND o.metric_id IS goals.metric_id AND o.ends_on IS NULL
                    AND o.deleted_at IS NULL AND o.scope_key = {SCOPE_KEY})
                 THEN NULL ELSE {SCOPE_KEY} END"
            )
        } else {
            SCOPE_KEY.to_owned()
        };
        self.execute(
            &format!("UPDATE goals SET scope_key = {key} WHERE id = ?1"),
            [goal_id],
        )
    }

    fn bump_goal(&self, g: &Goal, now: DateTime<Utc>) -> Result<i64, Error> {
        let (version, op) = self.next_version("goals", &g.id, g.deleted_at)?;
        self.execute(
            "UPDATE goals SET updated_at=?2, version=?3, kind=?4 WHERE id=?1",
            params![
                g.id,
                codec::timestamp(now),
                version,
                g.kind.as_ref().map(codec::name)
            ],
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
        let both = Scope::new(
            vec![Target::project("project"), Target::epic("epic")],
            vec![Target::routine("task")],
        )
        .unwrap();
        for (scope, index) in [
            (Scope::default(), "sessions_by_day"),
            (
                Scope::new(vec![], vec![Target::project("kill")]).unwrap(),
                "sessions_by_day",
            ),
            (both, "sessions_by_day"),
            (
                Scope::new(vec![Target::routine("task")], vec![]).unwrap(),
                "sessions_by_item_day",
            ),
            (
                Scope::new(vec![Target::project("project")], vec![Target::epic("x")]).unwrap(),
                "sessions_by_project_day",
            ),
            (
                Scope::new(vec![Target::epic("epic")], vec![]).unwrap(),
                "sessions_by_epic_day",
            ),
        ] {
            let (sql, mut args) = sample_query(&scope, Some("focus"));
            args[0] = "2031-05-12".into();
            args[1] = "2031-05-18".into();
            let plan = store
                .all(
                    &format!("EXPLAIN QUERY PLAN {sql}"),
                    rusqlite::params_from_iter(args),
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
    /// Rule 1: the SQL pre-filter of goal values selects exactly the sessions
    /// the domain matcher counts among the sessions reports read.
    #[test]
    fn goal_sql_matches_the_domain_matcher_on_report_sessions() {
        use crate::reports::SessionScope;
        use chrono::{DateTime, TimeZone};
        use salah_domain::{
            day::{BlockKey, BoundaryId},
            epic::{Epic, EpicStatus},
            item::Repeat,
            tracking::{Item, Project, Session, SessionValue},
        };
        let at = |h: u32| -> DateTime<Utc> { Utc.with_ymd_and_hms(2031, 5, 12, h, 0, 0).unwrap() };
        let day = |d: u32| NaiveDate::from_ymd_opt(2031, 5, d).unwrap();
        let project = |id: &str, in_all_work: bool| Project {
            id: id.into(),
            name: id.into(),
            color: "#fff".into(),
            note: None,
            archived: false,
            in_all_work,
            tag_ids: vec![],
            created_at: at(1),
            updated_at: at(1),
            deleted_at: None,
            version: 1,
        };
        let epic = |id: &str, deleted: bool| Epic {
            id: id.into(),
            project_id: "career".into(),
            name: id.into(),
            note: None,
            status: EpicStatus::Active,
            finished_at: None,
            position: 0,
            created_at: at(1),
            updated_at: at(1),
            deleted_at: deleted.then(|| at(2)),
            version: 1,
        };
        let item = |id: &str, project: Option<&str>, epic: Option<&str>, repeat: Repeat| Item {
            id: id.into(),
            title: id.into(),
            project_id: project.map(Into::into),
            epic_id: epic.map(Into::into),
            metric_ids: None,
            block: Some(BoundaryId::Fajr),
            repeat,
            weekdays: None,
            day: Some(day(12)),
            end_day: None,
            planned_minutes: None,
            outcome_test: false,
            position: 0,
            created_at: at(1),
            updated_at: at(1),
            deleted_at: None,
            version: 1,
        };
        // (id, day, project, epic, item, minutes, focus, finished, deleted)
        type Seed<'a> = (
            &'a str,
            u32,
            Option<&'a str>,
            Option<&'a str>,
            Option<&'a str>,
            Option<i64>,
            Option<f64>,
            bool,
            bool,
        );
        #[rustfmt::skip]
        let seeds: [Seed; 12] = [
            ("cv", 12, Some("career"), Some("cv"), Some("task"), Some(30), Some(4.), true, false),
            ("gone", 13, Some("career"), Some("gone"), None, Some(20), Some(2.), true, false),
            ("quran", 13, Some("quran"), None, Some("hifz"), Some(15), Some(3.), true, false),
            ("tick", 14, Some("quran"), None, Some("hifz"), None, Some(5.), true, false),
            ("kill", 14, Some("kill"), None, None, Some(40), None, true, false),
            ("loose", 15, None, None, Some("inbox"), Some(10), Some(1.), true, false),
            ("archived", 15, Some("old"), None, None, Some(25), None, true, false),
            // A task moved below from career to quran: its settled session
            // keeps career, the one inside the settle buffer is re-stamped.
            ("settled", 12, Some("career"), None, Some("moved"), Some(12), Some(3.), true, false),
            ("restamped", 17, Some("career"), None, Some("moved"), Some(18), None, true, false),
            ("deleted", 16, Some("career"), None, None, Some(50), Some(4.), true, true),
            ("running", 16, Some("career"), None, None, None, None, false, false),
            ("outside", 19, Some("career"), None, None, Some(60), Some(4.), true, false),
        ];
        let mut store = Store::open_in_memory().unwrap();
        store
            .write(|x| {
                x.put_project(&project("career", true))?;
                x.put_project(&project("quran", true))?;
                x.put_project(&project("kill", false))?;
                x.put_project(&project("old", true))?;
                x.put_epic(&epic("cv", false))?;
                x.put_epic(&epic("gone", true))?;
                x.put_item(&item("task", Some("career"), Some("cv"), Repeat::Daily))?;
                x.put_item(&item("hifz", Some("quran"), None, Repeat::Daily))?;
                x.put_item(&item("moved", Some("career"), None, Repeat::None))?;
                x.put_item(&item("inbox", None, None, Repeat::None))?;
                for (id, d, project, epic, item, minutes, focus, finished, deleted) in seeds {
                    x.put_session(&Session {
                        id: id.into(),
                        item_id: item.map(Into::into),
                        project_id: project.map(Into::into),
                        epic_id: epic.map(Into::into),
                        block: BlockKey {
                            day: day(d),
                            start: BoundaryId::Fajr,
                        },
                        started_at: (!finished).then(|| at(3)),
                        ended_at: None,
                        minutes,
                        note: None,
                        values: focus
                            .map(|value| SessionValue {
                                metric_id: "focus".into(),
                                value,
                            })
                            .into_iter()
                            .collect(),
                        created_at: at(1),
                        updated_at: at(1),
                        deleted_at: deleted.then(|| at(4)),
                        version: 1,
                    })?;
                }
                // The move with a settle buffer from the 15th.
                let moved = item("moved", Some("quran"), None, Repeat::None);
                x.put_item(&moved)?;
                assert_eq!(x.restamp_sessions(&moved, day(15), at(5))?, ["restamped"]);
                Ok(())
            })
            .unwrap();
        // Archived after its work (archiving writes its pause span too).
        store
            .conn
            .execute_batch(
                "UPDATE projects SET archived=1 WHERE id='old';
                 INSERT INTO project_pauses (project_id, from_day, to_day) VALUES ('old', '2031-05-16', NULL);",
            )
            .unwrap();
        let (from, to) = (day(12), day(18));
        let sessions = store
            .report_sessions(
                &SessionScope {
                    from,
                    to,
                    project: None,
                    epic: None,
                    tag: None,
                    item: None,
                    measures: Default::default(),
                },
                None,
            )
            .unwrap();
        let p = Target::project;
        let scopes = [
            Scope::default(),
            Scope::new(vec![], vec![p("kill")]).unwrap(),
            Scope::new(vec![], vec![Target::epic("gone"), Target::routine("moved")]).unwrap(),
            Scope::new(vec![p("career")], vec![]).unwrap(),
            Scope::new(vec![p("career")], vec![Target::epic("gone")]).unwrap(),
            Scope::new(vec![p("old")], vec![]).unwrap(),
            Scope::new(vec![Target::epic("cv")], vec![]).unwrap(),
            Scope::new(vec![Target::epic("gone")], vec![]).unwrap(),
            Scope::new(vec![Target::routine("hifz")], vec![]).unwrap(),
            Scope::new(vec![Target::routine("moved")], vec![]).unwrap(),
            Scope::new(
                vec![p("quran"), Target::epic("cv")],
                vec![Target::routine("task")],
            )
            .unwrap(),
            Scope::nothing(),
        ];
        let sorted = |mut v: Vec<(NaiveDate, f64, f64)>| {
            v.sort_by(|a, b| (a.0, a.1, a.2).partial_cmp(&(b.0, b.1, b.2)).unwrap());
            v
        };
        let mut counted = 0;
        for scope in &scopes {
            for metric in [None, Some("focus")] {
                let domain = sorted(
                    sessions
                        .iter()
                        .map(|r| &r.session)
                        .filter(|s| scope.counts(Assignment::of(s)))
                        .filter_map(|s| {
                            let weight = s.minutes.unwrap_or(1).max(1) as f64;
                            let value = match metric {
                                None => s.minutes.unwrap_or(0) as f64,
                                Some(id) => s.values.iter().find(|v| v.metric_id == id)?.value,
                            };
                            Some((s.block.day, value, weight))
                        })
                        .collect(),
                );
                let sql = sorted(
                    store
                        .prematched_samples(scope, metric, from, to)
                        .unwrap()
                        .into_iter()
                        .map(|s| (s.day, s.value, s.weight))
                        .collect(),
                );
                assert_eq!(sql, domain, "{scope:?} {metric:?}");
                let values = sorted(store.scope_samples(scope, metric, from, to).unwrap());
                assert_eq!(values, domain, "{scope:?} {metric:?}");
                counted += domain.len();
            }
        }
        assert!(counted > 0);
        // The cases the seed is for: the removed epic counts nowhere, the
        // moved task counts toward each project by its stored stamp.
        let minutes = |scope: Scope| -> f64 {
            store
                .scope_samples(&scope, None, from, to)
                .unwrap()
                .iter()
                .map(|s| s.1)
                .sum()
        };
        assert_eq!(
            minutes(Scope::new(vec![Target::epic("gone")], vec![]).unwrap()),
            0.
        );
        assert_eq!(minutes(Scope::new(vec![p("career")], vec![]).unwrap()), 62.);
        assert_eq!(minutes(Scope::new(vec![p("quran")], vec![]).unwrap()), 33.);
        assert_eq!(minutes(Scope::new(vec![p("old")], vec![]).unwrap()), 25.);
        assert_eq!(minutes(Scope::default()), 170.);
    }
}
