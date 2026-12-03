use super::{
    Database, STEPS, assert_preserved, check_integrity, original_rows, phase4::populated_v4, rows,
};
use crate::{migrations, user_version};
use chrono::NaiveDate;
use rusqlite::{Connection, ErrorCode, types::Value};
use salah_domain::error::Error;

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn opt(value: Option<&str>) -> Value {
    value.map_or(Value::Null, text)
}

const MIGRATION_DAY: &str = "2031-05-15"; // a Thursday; its week ends on 2031-05-18

pub(super) fn migrate(db: &Database, conn: &mut Connection, steps: usize) -> Result<(), Error> {
    migrations::run_with_day(conn, Some(&db.path), &STEPS[..steps], &|| {
        Ok(MIGRATION_DAY.parse::<NaiveDate>().unwrap())
    })
}

/// A v7 file whose goals cover every v7 → v8 goal case. Columns: id, project, epic,
/// item, period, metric, direction, target, starts_on, ends_on, replaces_id,
/// position, deleted_at, version.
pub(super) fn populated_v7(db: &Database) -> Connection {
    let mut conn = populated_v4(db);
    migrate(db, &mut conn, 7).unwrap();
    conn.execute_batch(
        "-- A task moved after its work was recorded, a removed epic with a task, a
         -- direct session on that epic, and a reflection so every table has a row.
         UPDATE items SET project_id='q' WHERE id='errand';
         UPDATE epics SET deleted_at='2031-05-14T10:00:00Z', version=3 WHERE id='f';
         INSERT INTO reviews(id,week,note,created_at,updated_at,version)
         VALUES('w','2031-05-12','Made progress','2031-05-18','2031-05-18',1);
         INSERT INTO goals(id,project_id,epic_id,item_id,period,metric_id,direction,target,
             starts_on,ends_on,replaces_id,position,created_at,updated_at,deleted_at,version)
         VALUES
         -- Edited in a later period: one goal, two tiers.
         ('later',NULL,NULL,NULL,'week',NULL,'at_least',100,'2031-04-28','2031-05-04',NULL,0,
          '2031-04-28T08:00:00Z','2031-05-05T08:00:00Z',NULL,2),
         ('later-2',NULL,NULL,NULL,'week',NULL,'at_least',120,'2031-05-05',NULL,'later',1,
          '2031-05-05T08:00:00Z','2031-05-05T08:00:00Z',NULL,1),
         -- Edited inside its first period: the old row was soft-deleted.
         ('first','p',NULL,NULL,'day',NULL,'at_least',30,'2031-05-15',NULL,NULL,2,
          '2031-05-15T08:00:00Z','2031-05-15T09:00:00Z','2031-05-15T09:00:00Z',2),
         ('first-2','p',NULL,NULL,'day',NULL,'at_least',45,'2031-05-15',NULL,'first',3,
          '2031-05-15T09:00:00Z','2031-05-15T09:00:00Z',NULL,1),
         -- A removed lone goal.
         ('gone',NULL,'e',NULL,'week',NULL,'at_least',30,'2031-05-12',NULL,NULL,4,
          '2031-05-12T08:00:00Z','2031-05-12T09:00:00Z','2031-05-12T09:00:00Z',2),
         -- Goals on one-time tasks: ended with the migration day's period.
         ('task-day',NULL,NULL,'backlog','day',NULL,'at_least',20,'2031-05-12',NULL,NULL,5,
          '2031-05-12T08:00:00Z','2031-05-12T08:00:00Z',NULL,1),
         ('task-week',NULL,NULL,'once','week',NULL,'at_least',20,'2031-05-12',NULL,NULL,6,
          '2031-05-12T08:00:00Z','2031-05-12T08:00:00Z',NULL,1),
         -- Two active goals on one rule: the later position ends.
         ('dup-1','q',NULL,NULL,'week','focus','at_least',3,'2031-05-12',NULL,NULL,7,
          '2031-05-12T08:00:00Z','2031-05-12T08:00:00Z',NULL,1),
         ('dup-2','q',NULL,NULL,'week','focus','at_least',4,'2031-05-12',NULL,NULL,8,
          '2031-05-12T08:00:00Z','2031-05-12T08:00:00Z',NULL,1),
         -- A routine goal is kept.
         ('routine',NULL,NULL,'daily','week','focus','at_most',2,'2031-05-12',NULL,NULL,9,
          '2031-05-12T08:00:00Z','2031-05-12T08:00:00Z',NULL,1);",
    )
    .unwrap();
    assert_eq!(user_version(&conn).unwrap(), 7);
    check_integrity(&conn);
    conn
}

#[test]
fn v8_stores_session_assignment_collapses_goal_chains_and_keeps_a_backup() {
    let db = Database::new("horizon");
    let mut conn = populated_v7(&db);
    let before: Vec<_> = original_rows(&conn)
        .into_iter()
        .filter(|(sql, _)| {
            !sql.ends_with("FROM goals ORDER BY rowid")
                && !sql.ends_with("FROM sessions ORDER BY rowid")
        })
        .collect();
    let sessions_before = rows(
        &conn,
        "SELECT id,item_id,day,minutes,note,updated_at,version FROM sessions ORDER BY rowid",
    );
    let goals_before = rows(&conn, "SELECT * FROM goals ORDER BY rowid");
    migrate(&db, &mut conn, 8).unwrap();
    assert_eq!(user_version(&conn).unwrap(), 8);
    check_integrity(&conn);
    assert_preserved(&conn, &before);
    // The backup is the untouched v7 file.
    let backup = db.backup(7);
    assert_eq!(
        rows(&backup, "SELECT * FROM goals ORDER BY rowid"),
        goals_before
    );
    assert!(!backup.table_exists(None, "goal_tiers").unwrap());

    // Task sessions store the task's current project and live epic; direct
    // sessions keep what they were logged on. Nothing else changes.
    assert_eq!(
        rows(
            &conn,
            "SELECT id,item_id,day,minutes,note,updated_at,version FROM sessions ORDER BY rowid"
        ),
        sessions_before
    );
    let assignment = |id: &str| {
        rows(
            &conn,
            &format!("SELECT project_id, epic_id FROM sessions WHERE id='{id}'"),
        )
        .remove(0)
    };
    for (id, project, epic) in [
        ("lecture", Some("q"), Some("e")),
        ("cv", Some("q"), None),           // its epic was removed
        ("cv-epic", Some("q"), Some("f")), // direct work keeps its stored epic
        ("shop", Some("q"), None),         // the task moved from 'n' to 'q'
        ("loose", None, None),
        ("work", Some("p"), None),
        ("archive", Some("a"), None),
    ] {
        assert_eq!(assignment(id), [opt(project), opt(epic)], "{id}");
    }

    // Goals: one identity per v7 chain, tier rows at each live member's start.
    assert_eq!(
        rows(
            &conn,
            "SELECT id, period, direction, starts_on, ends_on, deleted_at IS NOT NULL, version
             FROM goals ORDER BY position"
        ),
        [
            ["later", "week", "at_least", "2031-04-28"]
                .map(text)
                .into_iter()
                .chain([Value::Null, Value::Integer(0), Value::Integer(3)])
                .collect::<Vec<_>>(),
            ["first", "day", "at_least", "2031-05-15"]
                .map(text)
                .into_iter()
                .chain([Value::Null, Value::Integer(0), Value::Integer(3)])
                .collect(),
            ["gone", "week", "at_least", "2031-05-12"]
                .map(text)
                .into_iter()
                .chain([Value::Null, Value::Integer(1), Value::Integer(2)])
                .collect(),
            ["task-day", "day", "at_least", "2031-05-12", MIGRATION_DAY]
                .map(text)
                .into_iter()
                .chain([Value::Integer(0), Value::Integer(2)])
                .collect(),
            ["task-week", "week", "at_least", "2031-05-12", "2031-05-18"]
                .map(text)
                .into_iter()
                .chain([Value::Integer(0), Value::Integer(2)])
                .collect(),
            ["dup-1", "week", "at_least", "2031-05-12"]
                .map(text)
                .into_iter()
                .chain([Value::Null, Value::Integer(0), Value::Integer(1)])
                .collect(),
            ["dup-2", "week", "at_least", "2031-05-12", "2031-05-18"]
                .map(text)
                .into_iter()
                .chain([Value::Integer(0), Value::Integer(2)])
                .collect(),
            ["routine", "week", "at_most", "2031-05-12"]
                .map(text)
                .into_iter()
                .chain([Value::Null, Value::Integer(0), Value::Integer(1)])
                .collect(),
        ]
    );
    let tiers = |id: &str| {
        rows(
            &conn,
            &format!(
                "SELECT from_day, floor, target, ceiling FROM goal_tiers
                 WHERE goal_id='{id}' ORDER BY from_day"
            ),
        )
    };
    let tier =
        |day: &str, target: f64| vec![text(day), Value::Null, Value::Real(target), Value::Null];
    assert_eq!(
        tiers("later"),
        [tier("2031-04-28", 100.), tier("2031-05-05", 120.)]
    );
    assert_eq!(tiers("first"), [tier("2031-05-15", 45.)]);
    assert_eq!(tiers("gone"), [tier("2031-05-12", 30.)]);
    assert_eq!(tiers("dup-2"), [tier("2031-05-12", 4.)]);
    assert_eq!(
        rows(
            &conn,
            "SELECT count(*) FROM goals WHERE id IN ('later-2','first-2')"
        ),
        [[Value::Integer(0)]]
    );
    assert!(!conn.column_exists(None, "goals", "target").unwrap());
    assert!(!conn.column_exists(None, "goals", "replaces_id").unwrap());

    // One active goal per scope, period and measure from now on; an ended or
    // removed goal frees its rule. at_most is allowed on minutes.
    let insert = |id: &str, project: &str, ends: Option<&str>| {
        conn.execute(
            "INSERT INTO goals(id,project_id,period,direction,starts_on,ends_on,position,
                created_at,updated_at,version)
             VALUES(?1,?2,'week','at_most','2031-05-19',?3,10,'2031-05-19','2031-05-19',1)",
            rusqlite::params![id, project, ends],
        )
    };
    insert("minutes-limit", "p", None).unwrap();
    let error = insert("second", "p", None).unwrap_err();
    assert_eq!(
        error.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation)
    );
    insert("ended", "p", Some("2031-05-25")).unwrap();
    let error = conn
        .execute(
            "INSERT INTO goals(id,project_id,period,metric_id,direction,starts_on,position,
                created_at,updated_at,version)
             VALUES('dup-3','q','week','focus','at_least','2031-05-19',11,'x','x',1)",
            [],
        )
        .unwrap_err();
    assert_eq!(
        error.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation)
    );
    for sql in [
        "INSERT INTO goal_tiers VALUES ('later','2031-05-12',NULL,0,NULL)",
        "INSERT INTO goal_tiers VALUES ('later','2031-05-12',-1,10,NULL)",
        "INSERT INTO goal_tiers VALUES ('later','2031-05-12',11,10,NULL)",
        "INSERT INTO goal_tiers VALUES ('later','2031-05-12',NULL,10,9)",
        "INSERT INTO goal_tiers VALUES ('later','2031-05-05',NULL,10,NULL)",
        "INSERT INTO goal_tiers VALUES ('missing','2031-05-12',NULL,10,NULL)",
        "UPDATE projects SET in_all_work=2 WHERE id='p'",
        "UPDATE items SET outcome_test=NULL WHERE id='once'",
    ] {
        let error = conn.execute(sql, []).expect_err(sql);
        assert_eq!(
            error.sqlite_error_code(),
            Some(ErrorCode::ConstraintViolation),
            "{sql}"
        );
    }
    conn.execute(
        "INSERT INTO goal_tiers VALUES ('later','2031-05-12',0,10,10)",
        [],
    )
    .unwrap();
    assert_eq!(
        rows(&conn, "SELECT DISTINCT in_all_work FROM projects"),
        [[Value::Integer(1)]]
    );
    assert_eq!(
        rows(&conn, "SELECT DISTINCT outcome_test FROM items"),
        [[Value::Integer(0)]]
    );

    // A second open finds v8 and writes nothing.
    let backups = db.backups();
    let mut reopened = Connection::open(&db.path).unwrap();
    migrations::run_with_day(&mut reopened, Some(&db.path), &STEPS[..8], &|| {
        panic!("already migrated")
    })
    .unwrap();
    assert_eq!(db.backups(), backups);
}

#[test]
fn v8_failure_leaves_the_v7_file_in_place() {
    let db = Database::new("horizon-failure");
    let mut conn = populated_v7(&db);
    let before = rows(&conn, "SELECT * FROM goals ORDER BY rowid");
    let error = migrations::run_with_day(&mut conn, Some(&db.path), STEPS, &|| {
        Err(Error::Config("clock unavailable".into()))
    })
    .unwrap_err();
    assert!(error.to_string().contains("clock unavailable"));
    assert_eq!(user_version(&conn).unwrap(), 7);
    assert_eq!(rows(&conn, "SELECT * FROM goals ORDER BY rowid"), before);
    assert!(!conn.table_exists(None, "goal_tiers").unwrap());
    assert!(db.backups().iter().all(|p| {
        !p.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("salah.db.bak-v7-")
    }));
    check_integrity(&conn);
}

#[test]
fn v8_collapses_a_chain_whose_latest_successor_was_removed_to_its_earlier_end() {
    let db = Database::new("horizon-removed-successor");
    let mut conn = populated_v7(&db);
    // Edited in a later period (the earlier member ended and stays live), then
    // the successor was removed inside its own first period.
    conn.execute_batch(
        "INSERT INTO goals(id,project_id,epic_id,item_id,period,metric_id,direction,target,
             starts_on,ends_on,replaces_id,position,created_at,updated_at,deleted_at,version)
         VALUES
         ('ended',NULL,'e',NULL,'week',NULL,'at_least',60,'2031-04-28','2031-05-04',NULL,20,
          '2031-04-28T08:00:00Z','2031-05-05T08:00:00Z',NULL,2),
         ('ended-2',NULL,'e',NULL,'week',NULL,'at_least',90,'2031-05-05',NULL,'ended',21,
          '2031-05-05T08:00:00Z','2031-05-06T08:00:00Z','2031-05-06T08:00:00Z',2);",
    )
    .unwrap();
    migrate(&db, &mut conn, 8).unwrap();
    check_integrity(&conn);
    // One live goal ending where the earlier member ended, with only its tier.
    assert_eq!(
        rows(
            &conn,
            "SELECT starts_on, ends_on, deleted_at IS NOT NULL, updated_at, version
             FROM goals WHERE id='ended'"
        ),
        [[
            text("2031-04-28"),
            text("2031-05-04"),
            Value::Integer(0),
            text("2031-05-06T08:00:00Z"),
            Value::Integer(4),
        ]]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT from_day, floor, target, ceiling FROM goal_tiers WHERE goal_id='ended'"
        ),
        [[
            text("2031-04-28"),
            Value::Null,
            Value::Real(60.),
            Value::Null
        ]]
    );
    assert_eq!(
        rows(&conn, "SELECT count(*) FROM goals WHERE id='ended-2'"),
        [[Value::Integer(0)]]
    );
}
