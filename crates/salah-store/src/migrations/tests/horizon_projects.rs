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

const SCOPES: &str = "SELECT goal_id, from_day, mode, project_id, epic_id, item_id FROM goal_scope
    ORDER BY goal_id, from_day, mode, project_id, epic_id, item_id";

/// A v11 file with its goals and horizons replaced by the cases below.
fn v11(db: &Database) -> rusqlite::Connection {
    let mut conn = populated_v7(db);
    migrate(db, &mut conn, 11).unwrap();
    conn.execute_batch(
        "DELETE FROM checkpoint_decisions; DELETE FROM checkpoint_reviews;
         DELETE FROM goal_tiers; DELETE FROM goal_scope; DELETE FROM goals;
         DELETE FROM horizons;
         -- Projects: p Reading, q Career (epic e, routine course), n Errands;
         -- a is archived, d removed.
         INSERT INTO horizons(id,name,start_day,position,created_at,updated_at,version)
         VALUES ('qh','Quran','2031-05-01',0,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
                ('all','All','2031-05-02',1,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
                ('empty','Empty','2031-05-03',2,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
                ('gone','Gone goals','2031-05-04',3,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1),
                ('back','Back to all','2031-05-05',4,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',1);
         INSERT INTO horizons(id,name,start_day,position,ended_on,created_at,updated_at,version)
         VALUES ('done','Done','2031-05-01',5,'2031-05-08','2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',2);
         INSERT INTO goals(id,horizon_id,period,direction,starts_on,ends_on,position,
             created_at,updated_at,deleted_at,version)
         VALUES ('epic','qh','week','at_least','2031-05-05',NULL,0,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,2),
                ('routine','qh','day','at_least','2031-05-05',NULL,1,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,2),
                ('old','qh','day','at_least','2031-05-05','2031-05-10',5,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,2),
                ('ended','done','day','at_least','2031-05-05','2031-05-08',6,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,2),
                ('aw','all','day','at_least','2031-05-05',NULL,2,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,1),
                ('removed','gone','day','at_least','2031-05-05',NULL,3,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z','2031-05-06T08:00:00Z',2),
                ('again','back','week','at_least','2031-05-05',NULL,4,'2031-05-01T08:00:00Z','2031-05-01T08:00:00Z',NULL,2);
         INSERT INTO goal_tiers(goal_id,from_day,target)
         VALUES ('epic','2031-05-05',60),('routine','2031-05-05',30),('aw','2031-05-05',120),
                ('removed','2031-05-05',10),('again','2031-05-05',300),
                ('old','2031-05-05',10),('ended','2031-05-05',10);
         -- 'epic' counted Reading first, then only the Career epic: its
         -- current Counts bring Career. The routine goal brings Reading. A goal
         -- ended before the migration day (2031-05-15) of a running horizon
         -- brings nothing; one ended with its horizon still counts.
         INSERT INTO goal_scope(goal_id,from_day,mode,project_id,epic_id,item_id)
         VALUES ('epic','2031-05-05','include','p',NULL,NULL),
                ('epic','2031-05-12','include',NULL,'e',NULL),
                ('routine','2031-05-05','include',NULL,NULL,'daily'),
                ('aw','2031-05-05','exclude','n',NULL,NULL),
                ('removed','2031-05-05','include','p',NULL,NULL),
                ('again','2031-05-05','include','q',NULL,NULL),
                ('again','2031-05-12','all',NULL,NULL,NULL),
                ('old','2031-05-05','include','n',NULL,NULL),
                ('ended','2031-05-05','include','p',NULL,NULL);",
    )
    .unwrap();
    conn
}

fn listed(conn: &rusqlite::Connection) -> Vec<Vec<Value>> {
    rows(
        conn,
        "SELECT hp.horizon_id, p.name, hp.position, hp.added_on FROM horizon_projects hp
         JOIN projects p ON p.id = hp.project_id ORDER BY hp.horizon_id, hp.position",
    )
}

#[test]
fn v12_back_fills_each_horizons_projects_from_its_goals_counts() {
    let db = Database::new("horizon-projects");
    let mut conn = v11(&db);
    let live: Vec<String> = rows(
        &conn,
        "SELECT name FROM projects WHERE deleted_at IS NULL AND archived=0
         ORDER BY lower(name), id",
    )
    .into_iter()
    .map(|r| match &r[0] {
        Value::Text(t) => t.clone(),
        other => panic!("{other:?}"),
    })
    .collect();
    assert!(live.contains(&"Errands".to_owned()) && !live.contains(&"Last term".to_owned()));
    let sessions = rows(&conn, "SELECT * FROM sessions ORDER BY id");
    let goals = rows(&conn, "SELECT * FROM goals ORDER BY id");
    let tiers = rows(&conn, "SELECT * FROM goal_tiers ORDER BY goal_id, from_day");
    let scopes = rows(&conn, SCOPES);
    migrate(&db, &mut conn, 12).unwrap();
    assert_eq!(user_version(&conn).unwrap(), 12);
    check_integrity(&conn);
    assert!(
        !db.backup(11)
            .table_exists(None, "horizon_projects")
            .unwrap()
    );
    // Only horizon_projects is filled: sessions, goals, tiers and every
    // scope row (the all-work goals' included) are unchanged.
    assert_eq!(rows(&conn, "SELECT * FROM sessions ORDER BY id"), sessions);
    assert_eq!(rows(&conn, "SELECT * FROM goals ORDER BY id"), goals);
    assert_eq!(
        rows(&conn, "SELECT * FROM goal_tiers ORDER BY goal_id, from_day"),
        tiers
    );
    assert_eq!(rows(&conn, SCOPES), scopes);

    let mut expected: Vec<Vec<Value>> = Vec::new();
    let mut push = |h: &str, names: &[&str], start: &str| {
        for (i, name) in names.iter().enumerate() {
            expected.push(vec![
                text(h),
                text(name),
                Value::Integer(i as i64),
                text(start),
            ]);
        }
    };
    // An all-work goal brings every live, non-archived project outside its
    // Except list; a goal back on all work brings them all.
    let all: Vec<&str> = live.iter().map(String::as_str).collect();
    let except: Vec<&str> = all.iter().copied().filter(|n| *n != "Errands").collect();
    push("all", &except, "2031-05-02");
    push("back", &all, "2031-05-05");
    push("done", &["Reading"], "2031-05-01");
    // Include entries: the epic's project and the routine's project, by name
    // (not Errands, whose goal ended before the migration day).
    push("qh", &["Career", "Reading"], "2031-05-01");
    expected.sort_by(|a, b| {
        let key = |r: &Vec<Value>| match (&r[0], &r[2]) {
            (Value::Text(h), Value::Integer(p)) => (h.clone(), *p),
            _ => unreachable!(),
        };
        key(a).cmp(&key(b))
    });
    // The horizon without goals and the one with only a removed goal get
    // nothing.
    assert_eq!(listed(&conn), expected);

    // The all-work goals stay all work.
    drop(conn);
    let store = Store::open(&db.path).unwrap();
    for id in ["aw", "again"] {
        let g = store.goal(id).unwrap().unwrap();
        assert!(g.current_scope().all_work(), "{id}");
        assert!(!g.current_scope().none, "{id}");
    }
    assert_eq!(
        store.horizon_project_ids("qh").unwrap().len(),
        2,
        "stored list is readable"
    );
}

#[test]
fn v12_goal_scope_accepts_the_empty_counts_marker_only_without_a_target() {
    let db = Database::new("horizon-projects-none");
    let mut conn = v11(&db);
    migrate(&db, &mut conn, 12).unwrap();
    conn.execute(
        "INSERT INTO goal_scope(goal_id,from_day,mode) VALUES ('epic','2031-05-19','none')",
        [],
    )
    .unwrap();
    for sql in [
        "INSERT INTO goal_scope(goal_id,from_day,mode,project_id) VALUES ('aw','2031-05-19','none','p')",
        "INSERT INTO goal_scope(goal_id,from_day,mode) VALUES ('aw','2031-05-19','other')",
        "INSERT INTO goal_scope(goal_id,from_day,mode) VALUES ('aw','2031-05-19','include')",
        "INSERT INTO horizon_projects(horizon_id,project_id,position,added_on) VALUES ('qh','q',9,'2031-05-01')",
    ] {
        assert!(conn.execute(sql, []).is_err(), "{sql}");
    }
    drop(conn);
    let store = Store::open(&db.path).unwrap();
    let g = store.goal("epic").unwrap().unwrap();
    assert!(g.current_scope().none);
    assert!(!g.current_scope().all_work());
}
