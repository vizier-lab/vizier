//! Fills `session_history.text` for entries saved before the column existed, in the
//! background, so a large history does not delay start-up. Tracked in #82.

use anyhow::Result;

use crate::schema::SessionHistory;
use crate::storage::sql::{Connection, OptionalExtension, SqlStore, params};

#[cfg(test)]
#[path = "history_text_fill_tests.rs"]
mod tests;

/// The uid of the last entry looked at.
const POSITION: &str = "search.history_text_backfill";
const DONE: &str = "search.history_text_backfill_done";
const BATCH: usize = 500;

/// Whether older entries are still waiting to become searchable.
pub fn pending(store: &SqlStore) -> Result<bool> {
    Ok(state(&store.lock()?, DONE)?.is_none())
}

/// Fill in the background until done. A failure is logged and the next start resumes.
pub fn spawn(store: SqlStore) {
    tokio::spawn(async move {
        loop {
            let batch = store.clone();
            match tokio::task::spawn_blocking(move || fill_batch(&batch, BATCH)).await {
                Ok(Ok(true)) => break,
                // Leave the database to everyone else between batches.
                Ok(Ok(false)) => tokio::time::sleep(std::time::Duration::from_millis(5)).await,
                Ok(Err(e)) => {
                    tracing::error!(
                        "could not make older messages searchable, will continue on the next start: {e:#}"
                    );
                    break;
                }
                Err(e) => {
                    tracing::error!("the message indexing task stopped: {e}");
                    break;
                }
            }
        }
    });
}

/// One batch, in its own transaction. `true` when nothing is left.
fn fill_batch(store: &SqlStore, size: usize) -> Result<bool> {
    let conn = store.lock()?;
    if state(&conn, DONE)?.is_some() {
        return Ok(true);
    }
    let tx = conn.transaction()?;
    let after = state(&tx, POSITION)?.unwrap_or_default();
    let rows = tx.query_all(
        &format!("SELECT uid, data FROM session_history WHERE uid > ?1 ORDER BY uid LIMIT {size}"),
        params![after],
    )?;
    if rows.is_empty() {
        save_state(&tx, DONE, "true")?;
        tx.commit()?;
        if !after.is_empty() {
            tracing::info!("older messages are now searchable");
        }
        return Ok(true);
    }
    let mut last = after;
    for row in &rows {
        last = row.get(0)?;
        let data: String = row.get(1)?;
        let Ok(entry) = serde_json::from_str::<SessionHistory>(&data) else {
            continue;
        };
        if let Some((author, text)) = entry.content.searchable_text() {
            tx.execute(
                "UPDATE session_history SET author = ?2, text = ?3 WHERE uid = ?1 AND text IS NULL",
                params![last, author.as_str(), text],
            )?;
        }
    }
    save_state(&tx, POSITION, &last)?;
    tx.commit()?;
    Ok(false)
}

fn state(conn: &Connection<'_>, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM state WHERE key = ?1", params![key], |r| r.get(0))
        .optional()?)
}

fn save_state(conn: &Connection<'_>, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO state (key, value) VALUES (?1, ?2) \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
