use super::{
    Database, STEPS, check_integrity,
    horizon::{migrate, populated_v7},
    rows,
};
use crate::{migrations, user_version};
use rusqlite::{ErrorCode, types::Value};

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn int(value: i64) -> Value {
    Value::Integer(value)
}

fn columns(conn: &rusqlite::Connection, table: &str) -> Vec<String> {
    rows(
        conn,
        &format!("SELECT name FROM pragma_table_info('{table}')"),
    )
    .into_iter()
    .map(|r| match &r[0] {
        Value::Text(t) => t.clone(),
        _ => unreachable!(),
    })
    .collect()
}

#[test]
fn v9_without_horizon_rows_reshapes_the_tables_and_keeps_a_v8_backup() {
    let db = Database::new("many-horizons-empty");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 8).unwrap();
    conn.execute(
        "INSERT INTO excused_days(id,day,reason,created_at,updated_at,version)
         VALUES ('x','2031-05-14','sick','t','t',1)",
        [],
    )
    .unwrap();
    let goals = rows(&conn, "SELECT * FROM goals ORDER BY rowid");
    migrate(&db, &mut conn, 9).unwrap();
    assert_eq!(user_version(&conn).unwrap(), 9);
    check_integrity(&conn);
    assert_eq!(rows(&conn, "SELECT * FROM goals ORDER BY rowid"), goals);
    assert!(db.backup(8).table_exists(None, "horizons").unwrap());
    // Excused days are gone; the v8 backup keeps them.
    assert!(db.backup(8).table_exists(None, "excused_days").unwrap());
    assert!(!conn.table_exists(None, "excused_days").unwrap());
    assert_eq!(
        columns(&conn, "horizons"),
        [
            "id",
            "name",
            "start_day",
            "length_days",
            "checkpoint_every",
            "block_days",
            "outcome",
            "position",
            "ended_on",
            "created_at",
            "updated_at",
            "deleted_at",
            "version"
        ]
    );
    assert_eq!(
        columns(&conn, "horizon_projects"),
        [
            "id",
            "horizon_id",
            "project_id",
            "kind",
            "joined_on",
            "left_on",
            "position",
            "created_at",
            "updated_at",
            "deleted_at",
            "version"
        ]
    );
    assert_eq!(
        columns(&conn, "checkpoint_reviews"),
        [
            "id",
            "horizon_id",
            "checkpoint",
            "day",
            "note",
            "focus_project_id",
            "horizon_decision",
            "renew_length_days",
            "created_at",
            "updated_at",
            "deleted_at",
            "version"
        ]
    );
    assert_eq!(
        columns(&conn, "checkpoint_decisions"),
        ["review_id", "horizon_project_id", "decision", "note"]
    );
    // Several running horizons; one live review per horizon checkpoint.
    conn.execute_batch(
        "INSERT INTO horizons(id,name,start_day,position,created_at,updated_at,version)
         VALUES ('a','Quran 1000','2027-01-01',0,'t','t',1),
                ('b','Career season','2027-01-15',1,'t','t',1);
         INSERT INTO horizon_projects(id,horizon_id,project_id,kind,joined_on,position,
             created_at,updated_at,version)
         VALUES ('m1','a','q','growth','2027-01-01',0,'t','t',1),
                ('m2','b','q','growth','2027-01-15',0,'t','t',1);
         INSERT INTO checkpoint_reviews(id,horizon_id,checkpoint,day,created_at,updated_at,
             version) VALUES ('r1','a',100,'2027-04-10','t','t',1);",
    )
    .unwrap();
    for sql in [
        "INSERT INTO horizon_projects(id,horizon_id,project_id,kind,joined_on,position,
             created_at,updated_at,version)
         VALUES ('m3','a','q','growth','2027-01-02',1,'t','t',1)",
        "INSERT INTO checkpoint_reviews(id,horizon_id,checkpoint,day,created_at,updated_at,
             version) VALUES ('r2','a',100,'2027-04-11','t','t',1)",
        "INSERT INTO checkpoint_reviews(id,horizon_id,checkpoint,day,horizon_decision,
             created_at,updated_at,version) VALUES ('r3','a',200,'2027-04-11','keep','t','t',1)",
        "INSERT INTO checkpoint_decisions VALUES ('r1','m1','renew',NULL)",
        "UPDATE horizons SET checkpoint_every=6 WHERE id='a'",
        "UPDATE horizons SET name='' WHERE id='a'",
    ] {
        let error = conn.execute(sql, []).expect_err(sql);
        assert_eq!(
            error.sqlite_error_code(),
            Some(ErrorCode::ConstraintViolation),
            "{sql}"
        );
    }
}

#[test]
fn v9_moves_a_common_length_to_the_horizon_and_merges_reviews_per_checkpoint() {
    let db = Database::new("many-horizons-rows");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 8).unwrap();
    conn.execute_batch(
        "-- An ended horizon whose spans differ, and the active one whose spans agree.
         INSERT INTO horizons(id,start_day,block_days,ended_on,created_at,updated_at,version)
         VALUES ('old','2026-01-01',50,'2026-06-01','2026-01-01T00:00:00Z','t',2),
                ('now','2027-01-01',100,NULL,'2026-12-01T00:00:00Z','t',1);
         INSERT INTO horizon_projects(id,horizon_id,project_id,kind,outcome,joined_on,
             length_days,checkpoint_every,left_on,position,created_at,updated_at,version)
         VALUES
         ('o1','old','q','growth','Read daily','2026-01-01',40,20,'2026-02-09',0,'t','t',1),
         ('o2','old','p','limit',NULL,'2026-01-01',NULL,20,'2026-06-01',1,'t','t',1),
         ('n1','now','q','growth',NULL,'2027-01-01',1000,100,NULL,0,'t','t',1),
         ('n2','now','p','maintenance','Stay fit','2027-01-01',1000,100,NULL,1,'t','t',1),
         ('n3','now','q','growth',NULL,'2026-12-01',1000,100,'2026-12-31',2,'t','t',1);
         INSERT INTO checkpoint_reviews(id,horizon_id,day,note,created_at,updated_at,version)
         VALUES ('r1','now','2027-04-10','First','2027-04-10T10:00:00Z','t',1),
                ('r2','now','2027-04-12',NULL,'2027-04-12T10:00:00Z','t',1),
                ('r3','old','2026-01-21',NULL,'2026-01-21T10:00:00Z','t',1);
         INSERT INTO checkpoint_decisions(review_id,horizon_project_id,checkpoint,decision,note)
         VALUES ('r1','n1',100,'keep','Fine'),
                ('r2','n2',100,'adjust',NULL),
                ('r3','o1',20,'keep',NULL),
                ('r3','o2',20,'renew',NULL);",
    )
    .unwrap();
    migrate(&db, &mut conn, 9).unwrap();
    check_integrity(&conn);
    assert_eq!(
        rows(
            &conn,
            "SELECT id,name,start_day,length_days,checkpoint_every,block_days,outcome,position,
                ended_on,version FROM horizons ORDER BY position"
        ),
        [
            vec![
                text("old"),
                text("Horizon"),
                text("2026-01-01"),
                Value::Null,
                int(20),
                int(50),
                text("Read daily"),
                int(0),
                text("2026-06-01"),
                int(2)
            ],
            vec![
                text("now"),
                text("Horizon"),
                text("2027-01-01"),
                int(1000),
                int(100),
                int(100),
                text("Stay fit"),
                int(1),
                Value::Null,
                int(1)
            ],
        ]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT id,horizon_id,kind,joined_on,left_on FROM horizon_projects ORDER BY id"
        )
        .len(),
        5
    );
    // r2 shared checkpoint 100 with r1: merged into r1 and kept as deleted history.
    assert_eq!(
        rows(
            &conn,
            "SELECT id,horizon_id,checkpoint,note,deleted_at IS NOT NULL
             FROM checkpoint_reviews ORDER BY id"
        ),
        [
            vec![text("r1"), text("now"), int(100), text("First"), int(0)],
            vec![text("r2"), text("now"), int(100), Value::Null, int(1)],
            vec![text("r3"), text("old"), int(20), Value::Null, int(0)],
        ]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT review_id,horizon_project_id,decision,note FROM checkpoint_decisions
             ORDER BY review_id, horizon_project_id"
        ),
        [
            vec![text("r1"), text("n1"), text("keep"), text("Fine")],
            vec![text("r1"), text("n2"), text("adjust"), Value::Null],
            vec![text("r3"), text("o1"), text("keep"), Value::Null],
            vec![text("r3"), text("o2"), text("keep"), Value::Null],
        ]
    );
    // A second open finds v9 and writes nothing.
    let backups = db.backups();
    let mut reopened = rusqlite::Connection::open(&db.path).unwrap();
    migrations::run_with_day(&mut reopened, Some(&db.path), &STEPS[..9], &|| {
        panic!("already migrated")
    })
    .unwrap();
    assert_eq!(db.backups(), backups);
}
