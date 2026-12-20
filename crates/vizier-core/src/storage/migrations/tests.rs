use super::*;
use crate::storage::sql::SqlStore;
use crate::storage::sqlite::SqlStorage;

/// A database as the previous version left it.
fn baseline() -> SqlStore {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    SqlStorage::init_baseline(&conn).unwrap();
    SqlStore::sqlite(conn)
}

fn versions(conn: &Connection<'_>) -> Vec<i64> {
    conn.prepare("SELECT version FROM schema_migration ORDER BY version")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<crate::storage::sql::Result<_>>()
        .unwrap()
}

#[test]
fn steps_apply_once_and_in_order() {
    let store = baseline();
    let conn = store.lock().unwrap();
    apply(&conn, 1).unwrap();
    assert_eq!(versions(&conn), vec![0, 1]);
    apply_all(&conn).unwrap();
    apply_all(&conn).unwrap();
    let mut expected = vec![0];
    expected.extend(STEPS.iter().map(|s| s.version));
    assert_eq!(versions(&conn), expected);
}

#[test]
fn a_newer_schema_is_refused() {
    let store = baseline();
    let conn = store.lock().unwrap();
    apply_all(&conn).unwrap();
    conn.execute(
        "INSERT INTO schema_migration (version, name, applied_at) VALUES (999, 'future', 0)",
        [],
    )
    .unwrap();
    let err = apply_all(&conn).unwrap_err().to_string();
    assert!(err.contains("999 is newer"), "{err}");
}

#[test]
fn a_failing_step_changes_nothing() {
    let store = baseline();
    let conn = store.lock().unwrap();
    // The second step adds this column, so it cannot.
    conn.execute_batch("ALTER TABLE session_history ADD COLUMN author TEXT").unwrap();
    let err = format!("{:#}", apply_all(&conn).unwrap_err());
    assert!(err.contains("0002_history_text"), "{err}");
    assert_eq!(versions(&conn), vec![0, 1]);
    let columns: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('session_history') WHERE name = 'text'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(columns, 0);
}

#[test]
fn an_unreadable_row_is_kept_aside() {
    let store = baseline();
    let conn = store.lock().unwrap();
    apply(&conn, 1).unwrap();
    quarantine::quarantine(&conn, "task", "a/b", "{not json", "expected value").unwrap();
    let row: (String, String, String) = conn
        .query_row(
            "SELECT source_table, row_key, data FROM storage_quarantine",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(row, ("task".into(), "a/b".into(), "{not json".into()));
}
