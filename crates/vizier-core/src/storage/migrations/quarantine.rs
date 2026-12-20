//! Rows a conversion could not read, kept unchanged for repair. Tracked in #82.

use anyhow::Result;

use crate::storage::sql::{Backend, Connection, params};

/// SQLite's table. PostgreSQL has it as `0027_storage_quarantine.sql`.
pub(super) fn create(conn: &Connection<'_>) -> Result<()> {
    if conn.backend() == Backend::Sqlite {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS storage_quarantine (
                id             INTEGER PRIMARY KEY AUTOINCREMENT,
                source_table   TEXT    NOT NULL,
                row_key        TEXT    NOT NULL,
                data           TEXT    NOT NULL,
                error          TEXT    NOT NULL,
                quarantined_at INTEGER NOT NULL
            )",
        )?;
    }
    Ok(())
}

/// Keep one unreadable row and say so. The row's content is never logged.
pub fn quarantine(
    conn: &Connection<'_>,
    source_table: &str,
    row_key: &str,
    data: &str,
    error: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO storage_quarantine (source_table, row_key, data, error, quarantined_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![source_table, row_key, data, error, crate::time::now().timestamp_millis()],
    )?;
    tracing::warn!(
        table = source_table,
        row = row_key,
        "could not read a stored row; it is kept in storage_quarantine: {error}"
    );
    Ok(())
}
