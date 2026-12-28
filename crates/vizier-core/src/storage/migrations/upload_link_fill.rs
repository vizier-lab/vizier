//! Links the uploads stored before `upload_link` existed to their conversations, in the
//! background. Until it is done an older file may be refused. Tracked in #82.

use std::collections::BTreeMap;

use anyhow::Result;

use crate::file_manager::UPLOAD_URL;
use crate::schema::{SessionHistory, VizierAttachment, VizierSession};
use crate::storage::sql::{Connection, OptionalExtension, SqlStore, params};
use crate::storage::sqlite::upload::{link_attachment, link_upload};

#[cfg(test)]
#[path = "upload_link_fill_tests.rs"]
mod tests;

/// The uid of the last entry looked at.
const POSITION: &str = "uploads.link_fill";
/// The newest entry there was when links began to be kept.
const UNTIL: &str = "uploads.link_fill_until";
const DONE: &str = "uploads.link_fill_done";
const BATCH: usize = 500;

/// Mark where the older entries end. Runs before anyone can write: an id in a message's text
/// is taken as a link only in entries from before this point, so nobody can gain a file by
/// writing its id.
pub fn begin(store: &SqlStore) -> Result<()> {
    let conn = store.lock()?;
    if state(&conn, UNTIL)?.is_none() {
        let newest: Option<i64> =
            conn.query_row("SELECT MAX(seq) FROM session_history", params![], |row| row.get(0))?;
        save_state(&conn, UNTIL, &newest.unwrap_or(-1).to_string())?;
    }
    Ok(())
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
                        "could not link older files to their conversations, will continue on the next start: {e:#}"
                    );
                    break;
                }
                Err(e) => {
                    tracing::error!("the file linking task stopped: {e}");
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
    let Some(until) = state(&conn, UNTIL)?.and_then(|until| until.parse::<i64>().ok()) else {
        anyhow::bail!("the end of the older entries was not marked");
    };
    let tx = conn.transaction()?;
    let after = state(&tx, POSITION)?.unwrap_or_default();
    let rows = tx.query_all(
        &format!(
            "SELECT uid, data FROM session_history WHERE uid > ?1 AND (seq IS NULL OR seq <= ?2) \
             ORDER BY uid LIMIT {size}"
        ),
        params![after, until],
    )?;
    if rows.is_empty() {
        save_state(&tx, DONE, "true")?;
        tx.commit()?;
        if !after.is_empty() {
            tracing::info!("older files are linked to their conversations");
        }
        return Ok(true);
    }
    let mut last = after.clone();
    let mut sessions: BTreeMap<String, VizierSession> = BTreeMap::new();
    let mut by_uid: BTreeMap<String, VizierSession> = BTreeMap::new();
    for row in &rows {
        last = row.get(0)?;
        let data: String = row.get(1)?;
        let Ok(entry) = serde_json::from_str::<SessionHistory>(&data) else {
            continue;
        };
        let session = entry.vizier_session;
        for id in ids_in(&data) {
            link_upload(&tx, &session, &id)?;
        }
        by_uid.insert(last.clone(), session.clone());
        sessions.insert(session.to_slug(), session);
    }
    for (slug, session) in &sessions {
        let file_id = tx.dialect().json_text("data", &["file_id"]);
        for row in tx.query_all(
            &format!("SELECT {file_id} FROM session_file WHERE session_slug = ?1 AND agent_id = ?2"),
            params![slug, session.0],
        )? {
            if let Some(id) = row.get::<_, Option<String>>(0)? {
                link_upload(&tx, session, &id)?;
            }
        }
    }
    for row in tx.query_all(
        "SELECT history_uid, attachment FROM reply_audio WHERE history_uid > ?1 AND history_uid <= ?2",
        params![after, last],
    )? {
        let uid: String = row.get(0)?;
        let audio: String = row.get(1)?;
        if let (Some(session), Ok(audio)) = (by_uid.get(&uid), serde_json::from_str::<VizierAttachment>(&audio)) {
            link_attachment(&tx, session, &audio)?;
        }
    }
    save_state(&tx, POSITION, &last)?;
    tx.commit()?;
    Ok(false)
}

/// The uploads named anywhere in a stored entry: older messages also show files by address.
fn ids_in(data: &str) -> Vec<String> {
    data.split(UPLOAD_URL)
        .skip(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect::<String>())
        .filter(|id| !id.is_empty())
        .collect()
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
