//! Schema v13: one snapshot per upgrade run, goals_one_per_rule on scope_key,
//! the at_most floor trigger and the decision and horizon-name CHECKs.
use super::{
    Database, STEPS, check_integrity,
    horizon::{migrate, populated_v7},
    rows,
};
use crate::{Store, user_version};
use rusqlite::{Connection, ErrorCode, types::Value};

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn opt(value: Option<&str>) -> Value {
    value.map_or(Value::Null, text)
}

/// `sqlite_schema` with whitespace normalised, by type and name.
fn schema(conn: &Connection) -> Vec<Vec<Value>> {
    rows(
        conn,
        "SELECT type, name, tbl_name, sql FROM sqlite_schema
         WHERE name NOT LIKE 'sqlite_autoindex%' ORDER BY type, name",
    )
    .into_iter()
    .map(|row| {
        row.into_iter()
            .map(|v| match v {
                Value::Text(s) => Value::Text(s.split_whitespace().collect::<Vec<_>>().join(" ")),
                v => v,
            })
            .collect()
    })
    .collect()
}

#[test]
fn upgrade_from_v7_keeps_one_v7_snapshot_and_matches_a_fresh_schema() {
    let db = Database::new("guards-v7");
    let mut conn = populated_v7(&db);
    let v7_sessions = rows(&conn, "SELECT count(*) FROM sessions");
    // The fixture's own earlier run (from v4) left its snapshot.
    let earlier = db.backups();
    assert_eq!(earlier.len(), 1);
    migrate(&db, &mut conn, STEPS.len()).unwrap();
    assert_eq!(user_version(&conn).unwrap(), crate::schema_version());
    check_integrity(&conn);
    assert_eq!(rows(&conn, "SELECT count(*) FROM sessions"), v7_sessions);
    // One snapshot: the file as it was before the run, never pruned by it.
    let backups = db.backups();
    assert_eq!(backups.len(), 2);
    assert!(earlier.iter().all(|path| backups.contains(path)));
    let v7 = db.backup(7);
    assert!(!v7.table_exists(None, "horizons").unwrap());
    drop(v7);
    // Later opens are no-ops: nothing piles up.
    for _ in 0..3 {
        drop(Store::open(&db.path).unwrap());
        assert_eq!(db.backups(), backups);
    }

    let fresh = Database::new("guards-fresh");
    let store = Store::open(&fresh.path).unwrap();
    assert!(fresh.backups().is_empty());
    let fresh_schema = schema(&store.conn);
    assert!(
        fresh_schema
            .iter()
            .any(|row| row[1] == text("goals_one_per_rule"))
    );
    assert_eq!(schema(&conn), fresh_schema);
}

/// A v12 file with goals on the rule cases below.
fn v12(db: &Database) -> Connection {
    let mut conn = populated_v7(db);
    migrate(db, &mut conn, 12).unwrap();
    conn.execute_batch(
        "DELETE FROM checkpoint_decisions; DELETE FROM checkpoint_reviews;
         DELETE FROM goal_tiers; DELETE FROM goal_scope; DELETE FROM goals;
         DELETE FROM horizon_projects; DELETE FROM horizons;
         INSERT INTO horizons(id,name,start_day,position,created_at,updated_at,version)
         VALUES ('h','Quran','2031-05-01',0,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
                ('o','Other','2031-05-01',1,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1);
         INSERT INTO goals(id,horizon_id,period,metric_id,direction,starts_on,ends_on,position,
             created_at,updated_at,version)
         VALUES
         -- Same rule: the later created ends with the migration day's week.
         ('a1','h','week',NULL,'at_least','2031-05-05',NULL,1,'2031-05-02T08:00:00Z','2031-05-02T08:00:00Z',1),
         ('a2','h','week',NULL,'at_least','2031-05-12',NULL,0,'2031-05-03T08:00:00Z','2031-05-03T08:00:00Z',1),
         -- Another horizon, another measure, or an ended goal: no clash.
         ('b','o','week',NULL,'at_least','2031-05-05',NULL,2,'2031-05-04T08:00:00Z','2031-05-04T08:00:00Z',1),
         ('c','h','week','focus','at_least','2031-05-05',NULL,3,'2031-05-04T08:00:00Z','2031-05-04T08:00:00Z',1),
         ('e','h','week',NULL,'at_least','2031-04-28','2031-05-04',4,'2031-04-01T08:00:00Z','2031-04-01T08:00:00Z',1),
         -- The same set written in another order; the later one starts after
         -- the migration day and ends with its own first month.
         ('m1','h','month',NULL,'at_least','2031-05-01',NULL,5,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
         ('m2','h','month',NULL,'at_least','2031-06-01',NULL,6,'2031-05-02T08:00:00Z','2031-05-02T08:00:00Z',1),
         -- Empty Counts take no rule.
         ('n1','h','day',NULL,'at_least','2031-05-05',NULL,7,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
         ('n2','h','day',NULL,'at_least','2031-05-05',NULL,8,'2031-05-02T08:00:00Z','2031-05-02T08:00:00Z',1),
         -- All work: no rows, and a change back to all; the later one ends.
         ('w1','h','day',NULL,'at_most','2031-05-05',NULL,9,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
         ('w2','h','day',NULL,'at_most','2031-05-05',NULL,10,'2031-05-02T08:00:00Z','2031-05-02T08:00:00Z',1),
         -- Once on p, now on q: only the latest set is the rule.
         ('s1','h','day','focus','at_least','2031-05-05',NULL,11,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
         ('s2','h','day','focus','at_least','2031-05-05',NULL,12,'2031-05-02T08:00:00Z','2031-05-02T08:00:00Z',1);
         INSERT INTO goal_tiers(goal_id,from_day,target)
         SELECT id, starts_on, 10 FROM goals;
         INSERT INTO goal_scope(goal_id,from_day,mode,project_id,epic_id,item_id)
         VALUES ('a1','2031-05-05','include','p',NULL,NULL),
                ('a2','2031-05-12','include','p',NULL,NULL),
                ('b','2031-05-05','include','p',NULL,NULL),
                ('c','2031-05-05','include','p',NULL,NULL),
                ('e','2031-04-28','include','p',NULL,NULL),
                ('m1','2031-05-01','include','q',NULL,NULL),
                ('m1','2031-05-01','include',NULL,'e',NULL),
                ('m1','2031-05-01','exclude',NULL,NULL,'daily'),
                ('m2','2031-06-01','exclude',NULL,NULL,'daily'),
                ('m2','2031-06-01','include',NULL,'e',NULL),
                ('m2','2031-06-01','include','q',NULL,NULL),
                ('n1','2031-05-05','none',NULL,NULL,NULL),
                ('n2','2031-05-05','none',NULL,NULL,NULL),
                ('w2','2031-05-05','include','p',NULL,NULL),
                ('w2','2031-05-12','all',NULL,NULL,NULL),
                ('s1','2031-05-05','include','p',NULL,NULL),
                ('s1','2031-05-12','include','q',NULL,NULL),
                ('s2','2031-05-05','include','p',NULL,NULL);",
    )
    .unwrap();
    check_integrity(&conn);
    conn
}

#[test]
fn v13_keys_scope_sets_and_ends_the_later_goal_on_one_rule() {
    let db = Database::new("guards-rule");
    let mut conn = v12(&db);
    migrate(&db, &mut conn, 13).unwrap();
    check_integrity(&conn);
    let expected = [
        ("a1", Some("include:project:p"), None, 1),
        ("a2", Some("include:project:p"), Some("2031-05-18"), 2),
        ("b", Some("include:project:p"), None, 1),
        ("c", Some("include:project:p"), None, 1),
        ("e", Some("include:project:p"), Some("2031-05-04"), 1),
        (
            "m1",
            Some("exclude:routine:daily include:epic:e include:project:q"),
            None,
            1,
        ),
        (
            "m2",
            Some("exclude:routine:daily include:epic:e include:project:q"),
            Some("2031-06-30"),
            2,
        ),
        ("n1", None, None, 1),
        ("n2", None, None, 1),
        ("s1", Some("include:project:q"), None, 1),
        ("s2", Some("include:project:p"), None, 1),
        ("w1", Some("all"), None, 1),
        ("w2", Some("all"), Some("2031-05-15"), 2),
    ]
    .map(|(id, key, ends, version)| vec![text(id), opt(key), opt(ends), Value::Integer(version)]);
    assert_eq!(
        rows(
            &conn,
            "SELECT id, scope_key, ends_on, version FROM goals ORDER BY id"
        ),
        expected
    );
    // The guard: reopening an ended duplicate is refused; ending it again is fine.
    let err = conn
        .execute("UPDATE goals SET ends_on=NULL WHERE id='a2'", [])
        .unwrap_err();
    assert_eq!(
        err.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation)
    );
    conn.execute("UPDATE goals SET ends_on=NULL WHERE id='n2'", [])
        .unwrap();
}

#[test]
fn v13_checks_reject_an_at_most_floor_bad_decision_tiers_and_blank_names() {
    let db = Database::new("guards-checks");
    let mut conn = v12(&db);
    conn.execute_batch(
        "INSERT INTO checkpoint_reviews(id,horizon_id,checkpoint,day,created_at,updated_at,version)
         VALUES ('r','h',100,'2031-05-10','2031-05-10T08:00:00Z','2031-05-10T08:00:00Z',1);
         INSERT INTO checkpoint_decisions(review_id,goal_id,decision,floor,target,ceiling)
         VALUES ('r','a1','adjust',5,10,20);",
    )
    .unwrap();
    migrate(&db, &mut conn, 13).unwrap();
    check_integrity(&conn);
    assert_eq!(
        rows(
            &conn,
            "SELECT floor, target, ceiling FROM checkpoint_decisions"
        ),
        [[Value::Real(5.0), Value::Real(10.0), Value::Real(20.0)]]
    );
    for sql in [
        // w1 is at_most; a1 is at_least.
        "UPDATE goal_tiers SET floor=1 WHERE goal_id='w1'",
        "INSERT INTO goal_tiers(goal_id,from_day,floor,target) VALUES ('w1','2031-05-12',1,10)",
        "UPDATE checkpoint_decisions SET floor=11",
        "UPDATE checkpoint_decisions SET ceiling=9",
        "UPDATE horizons SET name=' ' WHERE id='h'",
        "UPDATE horizons SET name=char(9,10) WHERE id='h'",
    ] {
        let err = conn.execute(sql, []).expect_err(sql);
        assert_eq!(
            err.sqlite_error_code(),
            Some(ErrorCode::ConstraintViolation),
            "{sql}"
        );
    }
    conn.execute("UPDATE goal_tiers SET floor=1 WHERE goal_id='a1'", [])
        .unwrap();
    conn.execute("UPDATE horizons SET name=' Quran ' WHERE id='h'", [])
        .unwrap();
}
