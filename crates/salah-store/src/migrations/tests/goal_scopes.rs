use super::{
    Database, check_integrity,
    horizon::{migrate, populated_v7},
    rows,
};
use crate::{Store, user_version};
use rusqlite::{ErrorCode, types::Value};
use salah_domain::goal::{Scope, Target};

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

/// What a v9 all-work goal summed in `from..=to`: finished live minutes
/// outside projects with `in_all_work = 0`.
const V9_ALL_WORK: &str = "SELECT COALESCE(SUM(COALESCE(s.minutes,0)),0) FROM sessions s
    WHERE s.day BETWEEN ?1 AND ?2 AND s.deleted_at IS NULL
      AND (s.started_at IS NULL OR s.ended_at IS NOT NULL)
      AND (s.project_id IS NULL OR NOT EXISTS (SELECT 1 FROM projects p
           WHERE p.id=s.project_id AND p.in_all_work=0))";

#[test]
fn v10_moves_goal_scopes_to_include_rows_and_keeps_all_work_exclusions() {
    let db = Database::new("goal-scopes");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 9).unwrap();
    conn.execute("UPDATE projects SET in_all_work=0 WHERE id='q'", [])
        .unwrap();
    let (from, to) = ("2031-05-12", "2031-05-18");
    let all_work: f64 = conn
        .query_row(V9_ALL_WORK, [from, to], |r| r.get(0))
        .unwrap();
    let total: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(minutes),0) FROM sessions WHERE day BETWEEN ?1 AND ?2
             AND deleted_at IS NULL AND (started_at IS NULL OR ended_at IS NOT NULL)",
            [from, to],
            |r| r.get(0),
        )
        .unwrap();
    assert!(all_work < total, "seed work in the excluded project");
    let tiers = rows(&conn, "SELECT * FROM goal_tiers ORDER BY rowid");
    let goals = rows(
        &conn,
        "SELECT id,period,metric_id,direction,starts_on,ends_on,position,created_at,
            updated_at,deleted_at,version FROM goals ORDER BY rowid",
    );
    migrate(&db, &mut conn, 10).unwrap();
    assert_eq!(user_version(&conn).unwrap(), 10);
    check_integrity(&conn);
    assert!(db.backup(9).table_exists(None, "goals").unwrap());
    assert!(!db.backup(9).table_exists(None, "goal_scope").unwrap());
    assert_eq!(
        rows(&conn, "SELECT * FROM goal_tiers ORDER BY rowid"),
        tiers
    );
    assert_eq!(rows(&conn, "SELECT * FROM goals ORDER BY rowid"), goals);
    assert!(
        rows(
            &conn,
            "SELECT name FROM sqlite_schema WHERE name='goals_one_per_rule'"
        )
        .is_empty()
    );
    // One include row per scoped goal at its first day; the all-work goal
    // excludes the project excluded at migration time.
    assert_eq!(
        rows(
            &conn,
            "SELECT goal_id, from_day, mode, COALESCE(project_id, epic_id, item_id)
             FROM goal_scope ORDER BY goal_id"
        ),
        [
            ["dup-1", "2031-05-12", "include", "q"],
            ["dup-2", "2031-05-12", "include", "q"],
            ["first", "2031-05-15", "include", "p"],
            ["gone", "2031-05-12", "include", "e"],
            ["later", "2031-04-28", "exclude", "q"],
            ["routine", "2031-05-12", "include", "daily"],
            ["task-day", "2031-05-12", "include", "backlog"],
            ["task-week", "2031-05-12", "include", "once"],
        ]
        .map(|r| r.map(text).to_vec())
    );
    for sql in [
        "INSERT INTO goal_scope VALUES ('later','2031-05-12','all','q',NULL,NULL)",
        "INSERT INTO goal_scope VALUES ('later','2031-05-12','include','q','e',NULL)",
        "INSERT INTO goal_scope VALUES ('later','2031-05-12','include',NULL,NULL,NULL)",
        "INSERT INTO goal_scope VALUES ('later','2031-05-12','both','q',NULL,NULL)",
        "INSERT INTO goal_scope VALUES ('later','2031-04-28','exclude','q',NULL,NULL)",
    ] {
        let error = conn.execute(sql, []).expect_err(sql);
        assert_eq!(
            error.sqlite_error_code(),
            Some(ErrorCode::ConstraintViolation),
            "{sql}"
        );
    }
    drop(conn);
    // The store reads the same all-work value, now from the goal's own list,
    // and keeps it when the flag changes.
    let store = Store::open(&db.path).unwrap();
    let later = store.goal("later").unwrap().unwrap();
    assert_eq!(
        later.current_scope(),
        Scope::new(vec![], vec![Target::project("q")]).unwrap()
    );
    let sum = |store: &Store| -> f64 {
        store
            .goal_samples(
                &later,
                &later.current_scope(),
                from.parse().unwrap(),
                to.parse().unwrap(),
            )
            .unwrap()
            .iter()
            .map(|(_, v, _)| v)
            .sum()
    };
    assert_eq!(sum(&store), all_work);
    store
        .conn
        .execute("UPDATE projects SET in_all_work=1", [])
        .unwrap();
    assert_eq!(sum(&store), all_work);
    let first = store.goal("first").unwrap().unwrap();
    assert_eq!(
        first.current_scope(),
        Scope::new(vec![Target::project("p")], vec![]).unwrap()
    );
}
