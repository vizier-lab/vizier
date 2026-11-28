use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::apps::limits::{DRIVER_QUERY, PAGE_QUERY};

fn migrations(sql: &[&str]) -> Vec<Migration> {
    sql.iter()
        .enumerate()
        .map(|(index, sql)| Migration {
            seq: index as u32 + 1,
            sql: sql.to_string(),
        })
        .collect()
}

const HABIT: &str = "CREATE TABLE habit (id INTEGER PRIMARY KEY, name TEXT NOT NULL)";

fn database(dir: &tempfile::TempDir) -> AppDatabase {
    let database = AppDatabase::of(dir.path(), "ap_test").unwrap();
    database
        .begin_migration(&migrations(&[HABIT]), 1)
        .unwrap()
        .commit()
        .unwrap();
    database
}

fn write(db: &AppDatabase, sql: &str, params: &[Value]) -> Result<QueryOutcome, QueryError> {
    db.query(sql, params, QueryMode::Write, PAGE_QUERY)
}

fn read(db: &AppDatabase, sql: &str) -> Result<QueryOutcome, QueryError> {
    db.query(sql, &[], QueryMode::Read, PAGE_QUERY)
}

fn status(result: Result<QueryOutcome, QueryError>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(e) => e.status(),
    }
}

#[test]
fn a_write_is_kept_and_reports_its_changes_and_tables() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let out = write(&db, "INSERT INTO habit(name) VALUES (?)", &[json!("Read")]).unwrap();
    assert_eq!(out.changes, Some(1));
    assert_eq!(out.changed_tables, vec!["habit".to_string()]);

    let rows = read(&db, "SELECT id, name FROM habit").unwrap();
    assert_eq!(rows.columns, vec!["id", "name"]);
    assert_eq!(rows.rows, vec![vec![json!(1), json!("Read")]]);
    assert_eq!(rows.changes, None);
}

#[test]
fn values_round_trip_with_blobs_and_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let out = db
        .query(
            "SELECT ?1, ?2, ?3, ?4, ?5",
            &[
                json!(null),
                json!(true),
                json!(1.5),
                json!({"blob_base64": "aGk="}),
                json!(i64::MAX),
            ],
            QueryMode::Read,
            PAGE_QUERY,
        )
        .unwrap();
    assert_eq!(
        out.rows[0],
        vec![
            json!(null),
            json!(1),
            json!(1.5),
            json!({"blob_base64": "aGk="}),
            json!(i64::MAX)
        ]
    );
    for bad in [json!([1]), json!({"a": 1}), json!(u64::MAX)] {
        let refused = db.query("SELECT ?1", &[bad], QueryMode::Read, PAGE_QUERY);
        assert_eq!(status(refused), "refused");
    }
    let count = db.query("SELECT ?1", &[], QueryMode::Read, PAGE_QUERY);
    assert_eq!(status(count), "refused");
}

#[test]
fn changing_the_tables_needs_a_migration() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    for sql in [
        "DROP TABLE habit",
        "CREATE TABLE other (x)",
        "ALTER TABLE habit ADD COLUMN y",
        "-- a comment\n  DROP TABLE habit",
        "/* x */ ; CREATE INDEX i ON habit(name)",
        "WITH x AS (SELECT 1) DELETE FROM sqlite_master",
    ] {
        let refused = write(&db, sql, &[]);
        assert!(refused.is_err(), "{sql}: {refused:?}");
    }
    assert_eq!(db.tables().unwrap(), vec![TableInfo { name: "habit".into(), rows: 0 }]);
}

#[test]
fn nothing_reaches_outside_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let outside = dir.path().join("stolen.sqlite");
    let outside = outside.to_str().unwrap();
    for sql in [
        format!("ATTACH DATABASE '{outside}' AS y"),
        format!("VACUUM INTO '{outside}'"),
        format!("  vacuum into '{outside}'"),
        "DETACH DATABASE y".to_string(),
        "PRAGMA writable_schema = ON".to_string(),
        "PRAGMA journal_mode = DELETE".to_string(),
        "PRAGMA max_page_count = 100000000".to_string(),
        "SELECT load_extension('x')".to_string(),
        "BEGIN".to_string(),
        "COMMIT".to_string(),
        "SAVEPOINT a".to_string(),
        "SELECT 1; SELECT 2".to_string(),
    ] {
        let refused = write(&db, &sql, &[]);
        assert!(refused.is_err(), "{sql}: {refused:?}");
    }
    assert!(!std::path::Path::new(outside).exists());
    assert_eq!(status(read(&db, "PRAGMA table_info(habit)")), "ok");
    assert_eq!(status(read(&db, "SELECT name FROM pragma_table_info('habit')")), "ok");
}

#[test]
fn vizier_tables_are_readable_but_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    assert_eq!(read(&db, "SELECT seq FROM _vizier_migrations").unwrap().rows.len(), 1);
    for sql in [
        "INSERT INTO _vizier_migrations VALUES (9, 9, 'x', 9)",
        "UPDATE _VIZIER_MIGRATIONS SET sha256 = 'x'",
        "DELETE FROM _vizier_files",
    ] {
        assert_eq!(status(write(&db, sql, &[])), "refused", "{sql}");
    }
    let migration = migrations(&[HABIT, "DELETE FROM _vizier_migrations"]);
    assert!(matches!(
        db.begin_migration(&migration, 2),
        Err(MigrationError::Failed { seq: 2, .. })
    ));
    // A trigger that writes them is refused when it fires.
    let trigger = migrations(&[
        HABIT,
        "CREATE TRIGGER t AFTER INSERT ON habit BEGIN DELETE FROM _vizier_files; END",
    ]);
    if let Ok(pending) = db.begin_migration(&trigger, 2) {
        pending.commit().unwrap();
        let fired = write(&db, "INSERT INTO habit(name) VALUES ('x')", &[]);
        assert_eq!(status(fired), "refused");
    }
}

#[test]
fn a_read_cannot_write() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let refused = read(&db, "INSERT INTO habit(name) VALUES ('x')");
    assert_eq!(status(refused), "refused");
    assert_eq!(db.tables().unwrap()[0].rows, 0);
}

#[test]
fn a_runaway_query_times_out_and_a_big_one_is_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let endless = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) \
                   SELECT count(*) FROM c";
    let quick = QueryLimits {
        timeout: Duration::from_millis(200),
        ..PAGE_QUERY
    };
    let timed = db.query(endless, &[], QueryMode::Read, quick);
    assert_eq!(status(timed), "timeout");

    let many = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c LIMIT 6000) \
                SELECT x FROM c";
    assert_eq!(status(read(&db, many)), "too_large");
    assert_eq!(status(db.query(many, &[], QueryMode::Read, DRIVER_QUERY)), "ok");
    let wide = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c LIMIT 3000) \
                SELECT hex(randomblob(1024)) FROM c";
    assert_eq!(status(read(&db, wide)), "too_large");
}

#[test]
fn a_refused_write_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let tiny = QueryLimits {
        max_rows: 2,
        ..PAGE_QUERY
    };
    let sql = "INSERT INTO habit(name) VALUES ('a'), ('b'), ('c') RETURNING id";
    assert_eq!(status(db.query(sql, &[], QueryMode::Write, tiny)), "too_large");
    assert_eq!(db.tables().unwrap()[0].rows, 0);
    assert_eq!(
        status(write(&db, "INSERT INTO habit(name) VALUES (NULL)", &[])),
        "error"
    );
}

#[test]
fn the_database_cannot_grow_past_its_limit() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir).with_max_bytes(64 * 1024);
    let full = write(&db, "INSERT INTO habit(name) VALUES (hex(zeroblob(200000)))", &[]);
    assert_eq!(status(full), "too_large");
    assert_eq!(db.tables().unwrap()[0].rows, 0);
}

#[test]
fn migrations_are_append_only_and_all_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    write(&db, "INSERT INTO habit(name) VALUES ('Read')", &[]).unwrap();

    // A failing migration leaves everything, the good statement before it included.
    let failing = migrations(&[
        HABIT,
        "ALTER TABLE habit ADD COLUMN streak INTEGER NOT NULL DEFAULT 0",
        "CREATE TABLE habit (x)",
    ]);
    assert!(matches!(
        db.begin_migration(&failing, 2),
        Err(MigrationError::Failed { seq: 3, .. })
    ));
    assert_eq!(
        read(&db, "SELECT name FROM pragma_table_info('habit')").unwrap().rows.len(),
        2
    );

    // Dropped without a commit: undone.
    let good = migrations(&[HABIT, "ALTER TABLE habit ADD COLUMN streak INTEGER NOT NULL DEFAULT 0"]);
    let pending = db.begin_migration(&good, 2).unwrap();
    assert_eq!(pending.applied, vec![2]);
    drop(pending);
    assert_eq!(read(&db, "SELECT seq FROM _vizier_migrations").unwrap().rows.len(), 1);

    db.begin_migration(&good, 2).unwrap().commit().unwrap();
    assert_eq!(db.tables().unwrap()[0].rows, 1);

    // Nothing new: nothing applied.
    assert!(db.begin_migration(&good, 3).unwrap().applied.is_empty());

    for changed in [
        migrations(&[HABIT]),
        migrations(&[HABIT, "ALTER TABLE habit ADD COLUMN other TEXT"]),
    ] {
        assert!(matches!(
            db.begin_migration(&changed, 3),
            Err(MigrationError::NotAppendOnly(_))
        ));
    }
    let gap = vec![
        good[0].clone(),
        good[1].clone(),
        Migration { seq: 5, sql: "CREATE TABLE z (x)".into() },
    ];
    assert!(matches!(
        db.begin_migration(&gap, 3),
        Err(MigrationError::NotAppendOnly(_))
    ));
}

#[test]
fn a_migration_cannot_attach_or_end_the_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    for sql in [
        "COMMIT; CREATE TABLE z (x)",
        "ATTACH DATABASE 'y' AS y",
        "PRAGMA foreign_keys = OFF",
        "CREATE TABLE _vizier_mine (x)",
        "VACUUM",
    ] {
        assert!(
            db.begin_migration(&migrations(&[HABIT, sql]), 2).is_err(),
            "{sql}"
        );
    }
    assert_eq!(db.tables().unwrap().len(), 1);
}

#[test]
fn a_snapshot_is_a_database_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    write(&db, "INSERT INTO habit(name) VALUES ('Read')", &[]).unwrap();
    let target = dir.path().join("copy.sqlite");
    db.snapshot_to(&target).unwrap();
    let copy = rusqlite::Connection::open(&target).unwrap();
    let count: i64 = copy
        .query_row("SELECT COUNT(*) FROM habit", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert!(db.snapshot_to(&target).is_err());
}

#[test]
fn the_page_state_is_saved_in_order_and_kept_from_page_sql() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    assert_eq!(db.state().unwrap(), PageState::default());
    assert_eq!(db.save_state(&json!({"n": 1}), None).unwrap(), StateSaved::Saved(1));
    assert_eq!(db.save_state(&json!({"n": 2}), Some(0)).unwrap(), StateSaved::Stale(1));
    assert_eq!(db.save_state(&json!({"n": 2}), Some(1)).unwrap(), StateSaved::Saved(2));
    assert_eq!(db.state().unwrap().value, Some(json!({"n": 2})));
    assert_eq!(status(write(&db, "DELETE FROM _vizier_state", &[])), "refused");
}

#[test]
fn only_a_plain_app_id_names_a_database() {
    let dir = tempfile::tempdir().unwrap();
    for bad in ["", "ap_../x", "ap_a/b", "pg_abc", "..", "ap_a.b"] {
        assert!(AppDatabase::of(dir.path(), bad).is_err(), "{bad:?}");
    }
    let good = AppDatabase::of(dir.path(), "ap_Ab9").unwrap();
    assert!(good.path().starts_with(dir.path().join("apps").join("ap_Ab9")));
    assert!(good.tables().unwrap().is_empty());
}
