use super::{
    Database, check_integrity,
    horizon::{migrate, populated_v7},
    rows,
};
use crate::{Store, user_version};
use rusqlite::types::Value;

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn columns(conn: &rusqlite::Connection, table: &str) -> Vec<String> {
    rows(
        conn,
        &format!("SELECT name FROM pragma_table_info('{table}')"),
    )
    .into_iter()
    .map(|r| match &r[0] {
        Value::Text(t) => t.clone(),
        other => panic!("{other:?}"),
    })
    .collect()
}

const GOALS: &str = "SELECT id,period,metric_id,direction,starts_on,ends_on,position,created_at,
    updated_at,deleted_at,version FROM goals ORDER BY id";

#[test]
fn v11_puts_each_goal_in_the_horizon_of_its_project_and_moves_decisions_to_goals() {
    let db = Database::new("goals-in-horizons");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 10).unwrap();
    conn.execute_batch(
        "-- A removed horizon first by position, then A (p open, q closed) and B
         -- (q open). An ended horizon C has no attachments.
         INSERT INTO horizons(id,name,start_day,position,created_at,updated_at,deleted_at,version)
         VALUES ('x','Removed','2031-01-01',-1,'t','t','t',2);
         INSERT INTO horizons(id,name,start_day,position,created_at,updated_at,version)
         VALUES ('a','Quran 1000','2031-01-01',0,'t','t',1),
                ('b','Career','2031-02-01',1,'t','t',1);
         INSERT INTO horizons(id,name,start_day,position,ended_on,created_at,updated_at,version)
         VALUES ('c','Old','2030-01-01',2,'2030-06-01','t','t',1);
         INSERT INTO horizon_projects(id,horizon_id,project_id,kind,joined_on,left_on,position,
             created_at,updated_at,version)
         VALUES ('mx','x','p','limit','2031-01-01',NULL,0,'t','t',1),
                ('ma','a','p','growth','2031-01-01',NULL,0,'t','t',1),
                ('mq','a','q','process','2031-01-01','2031-03-01',1,'t','t',1),
                ('mb','b','q','maintenance','2031-02-01',NULL,0,'t','t',1);
         INSERT INTO checkpoint_reviews(id,horizon_id,checkpoint,day,created_at,updated_at,version)
         VALUES ('ra','a',100,'2031-04-10','2031-04-10T08:00:00Z','2031-04-10T08:00:00Z',1),
                ('rb','b',100,'2031-05-11','2031-05-11T08:00:00Z','2031-05-11T08:00:00Z',1);
         INSERT INTO checkpoint_decisions(review_id,horizon_project_id,decision,note)
         VALUES ('ra','ma','end','Done'),
                ('ra','mq','keep',NULL),
                ('rb','mb','adjust','Harder');",
    )
    .unwrap();
    let sessions = rows(&conn, "SELECT * FROM sessions ORDER BY id");
    let tiers = rows(&conn, "SELECT * FROM goal_tiers ORDER BY rowid");
    let scopes = rows(&conn, "SELECT * FROM goal_scope ORDER BY rowid");
    let goals = rows(&conn, GOALS);
    let horizons = rows(&conn, "SELECT * FROM horizons ORDER BY id");
    migrate(&db, &mut conn, 11).unwrap();
    assert_eq!(user_version(&conn).unwrap(), 11);
    check_integrity(&conn);
    assert!(
        db.backup(10)
            .table_exists(None, "horizon_projects")
            .unwrap()
    );
    assert!(!conn.table_exists(None, "horizon_projects").unwrap());
    // Nothing else changes: sessions, tiers, scopes, goal rows, horizons.
    assert_eq!(rows(&conn, "SELECT * FROM sessions ORDER BY id"), sessions);
    assert_eq!(
        rows(&conn, "SELECT * FROM goal_tiers ORDER BY rowid"),
        tiers
    );
    assert_eq!(
        rows(&conn, "SELECT * FROM goal_scope ORDER BY rowid"),
        scopes
    );
    assert_eq!(rows(&conn, GOALS), goals);
    assert_eq!(rows(&conn, "SELECT * FROM horizons ORDER BY id"), horizons);
    assert_eq!(
        columns(&conn, "checkpoint_decisions"),
        [
            "review_id",
            "goal_id",
            "decision",
            "note",
            "floor",
            "target",
            "ceiling"
        ]
    );
    // Goals counting q (directly, or through q's epic or tasks) go to B: its
    // open span wins over A's closed one and the removed horizon is skipped.
    // Goals counting p go to A; the all-work goal goes to the first live
    // horizon by position.
    assert_eq!(
        rows(
            &conn,
            "SELECT id, horizon_id, COALESCE(kind, '-') FROM goals ORDER BY id"
        ),
        [
            ["dup-1", "b", "maintenance"],
            ["dup-2", "b", "maintenance"],
            ["first", "a", "growth"],
            ["gone", "b", "maintenance"],
            ["later", "a", "-"],
            ["routine", "a", "growth"],
            ["task-day", "b", "maintenance"],
            ["task-week", "a", "growth"],
        ]
        .map(|r| r.map(text).to_vec())
    );
    // Each attachment decision moves to that horizon's goals on its project;
    // A's decision on q finds no goal of A counting q and is dropped.
    assert_eq!(
        rows(
            &conn,
            "SELECT review_id, goal_id, decision, COALESCE(note, '-')
             FROM checkpoint_decisions ORDER BY review_id, goal_id"
        ),
        [
            ["ra", "first", "end", "Done"],
            ["ra", "routine", "end", "Done"],
            ["ra", "task-week", "end", "Done"],
            ["rb", "dup-1", "adjust", "Harder"],
            ["rb", "dup-2", "adjust", "Harder"],
            ["rb", "gone", "adjust", "Harder"],
            ["rb", "task-day", "adjust", "Harder"],
        ]
        .map(|r| r.map(text).to_vec())
    );
    for sql in [
        "UPDATE goals SET horizon_id=NULL WHERE id='first'",
        "UPDATE goals SET kind='other' WHERE id='first'",
        "INSERT INTO checkpoint_decisions(review_id,goal_id,decision,floor) VALUES ('ra','later','adjust',3)",
    ] {
        assert!(conn.execute(sql, []).is_err(), "{sql}");
    }
    drop(conn);
    let store = Store::open(&db.path).unwrap();
    let first = store.goal("first").unwrap().unwrap();
    assert_eq!(first.horizon_id, "a");
    assert_eq!(store.horizon_goals("b", true).unwrap().len(), 3);
    let review = store.checkpoint_review("rb").unwrap().unwrap();
    assert_eq!(review.decisions.len(), 4);
}

#[test]
fn v11_without_a_horizon_creates_one_open_ended_horizon_for_the_goals() {
    let db = Database::new("goals-without-horizon");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 10).unwrap();
    let earliest: String = conn
        .query_row("SELECT MIN(starts_on) FROM goals", [], |r| r.get(0))
        .unwrap();
    migrate(&db, &mut conn, 11).unwrap();
    check_integrity(&conn);
    let made = rows(
        &conn,
        "SELECT name, start_day, length_days, checkpoint_every, block_days, ended_on,
            deleted_at IS NULL, version FROM horizons",
    );
    assert_eq!(
        made,
        [vec![
            text("Goals"),
            text(&earliest),
            Value::Null,
            Value::Integer(100),
            Value::Integer(100),
            Value::Null,
            Value::Integer(1),
            Value::Integer(1)
        ]]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT COUNT(*) FROM goals WHERE horizon_id = (SELECT id FROM horizons)"
        ),
        rows(&conn, "SELECT COUNT(*) FROM goals")
    );
}

#[test]
fn v11_creates_the_goals_horizon_removed_when_only_removed_goals_need_it() {
    let db = Database::new("goals-removed-only");
    let mut conn = populated_v7(&db);
    migrate(&db, &mut conn, 10).unwrap();
    conn.execute("UPDATE goals SET deleted_at='t'", []).unwrap();
    migrate(&db, &mut conn, 11).unwrap();
    check_integrity(&conn);
    assert_eq!(
        rows(&conn, "SELECT name, deleted_at IS NOT NULL FROM horizons"),
        [vec![text("Goals"), Value::Integer(1)]]
    );
    drop(conn);
    let store = Store::open(&db.path).unwrap();
    assert!(store.horizons(true).unwrap().is_empty());
}
