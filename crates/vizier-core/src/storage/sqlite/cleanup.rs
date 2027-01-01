//! The one implementation of [`CleanupStorage`], over SQLite and PostgreSQL.

use anyhow::Result;

use crate::schema::{VizierAttachment, VizierAttachmentContent, VizierSession};
use crate::storage::cleanup::{CleanupStorage, DatedSession, SessionCursor, Trimmed};
use crate::storage::sql::{OptionalExtension, params};
use crate::storage::sqlite::SqlStorage;

/// The rows of one conversation in `session_history`. A topic-less conversation is stored
/// with a NULL topic. `?1` agent, `?2` channel slug, `?3` topic or `''`.
const OF_SESSION: &str =
    "agent_id = ?1 AND channel = ?2 AND (topic = ?3 OR (?3 = '' AND topic IS NULL))";

/// [`OF_SESSION`], older than `?4`, optionally no later than sequence `?5`. Rows written
/// before messages had a sequence number have none, and are older than any that do.
fn old_rows(bounded: bool) -> String {
    if bounded {
        format!("{OF_SESSION} AND timestamp < ?4 AND (seq IS NULL OR seq <= ?5)")
    } else {
        format!("{OF_SESSION} AND timestamp < ?4")
    }
}

/// The upload id behind a stored `/api/v1/files/<id>` attachment.
pub(crate) fn upload_id(attachment: &VizierAttachment) -> Option<String> {
    match &attachment.content {
        VizierAttachmentContent::Local(url) | VizierAttachmentContent::Url(url) => url
            .strip_prefix("/api/v1/files/")
            .map(|id| id.split(['/', '?']).next().unwrap_or(id).to_string())
            .filter(|id| !id.is_empty()),
        _ => None,
    }
}

#[async_trait::async_trait]
impl CleanupStorage for SqlStorage {
    async fn sessions_with_history_before(
        &self,
        cutoff_ms: i64,
        after: Option<&SessionCursor>,
        limit: usize,
    ) -> Result<(Vec<DatedSession>, Option<SessionCursor>)> {
        let conn = self.conn.lock()?;
        let start = after.cloned().unwrap_or_default();
        let compare = if after.is_some() { ">" } else { ">=" };
        let groups: Vec<(String, String, String, i64, i64, Option<i64>, String)> = {
            let mut stmt = conn.prepare(&format!(
                "SELECT agent_id, channel, COALESCE(topic, ''), MIN(timestamp), MAX(timestamp), \
                 MAX(seq), MIN(uid) FROM session_history \
                 WHERE (agent_id, channel, COALESCE(topic, '')) {compare} (?2, ?3, ?4) \
                 GROUP BY agent_id, channel, COALESCE(topic, '') \
                 HAVING MIN(timestamp) < ?1 \
                 ORDER BY 1, 2, 3 LIMIT ?5"
            ))?;
            let rows = stmt.query_map(
                params![cutoff_ms, start.agent_id, start.channel, start.topic, limit as i64],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let next = (groups.len() >= limit).then(|| {
            let last = &groups[groups.len() - 1];
            SessionCursor { agent_id: last.0.clone(), channel: last.1.clone(), topic: last.2.clone() }
        });
        let mut out = Vec::with_capacity(groups.len());
        for (agent_id, channel, _, first_at, last_at, max_seq, uid) in groups {
            // The slug can't be turned back into a channel; a message carries the whole session.
            let data: Option<String> = conn
                .query_row("SELECT data FROM session_history WHERE uid = ?1", params![uid], |row| {
                    row.get(0)
                })
                .optional()?;
            let session = data
                .and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok())
                .and_then(|v| serde_json::from_value::<VizierSession>(v["vizier_session"].clone()).ok());
            match session {
                Some(session) => out.push(DatedSession { session, first_at, last_at, max_seq }),
                None => tracing::debug!(agent_id, channel, "cleanup: a conversation's session can't be read"),
            }
        }
        Ok((out, next))
    }

    async fn count_history_before(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<usize> {
        let conn = self.conn.lock()?;
        let topic = session.2.clone().unwrap_or_default();
        let sql = format!("SELECT COUNT(*) FROM session_history WHERE {}", old_rows(max_seq.is_some()));
        let n: i64 = match max_seq {
            Some(seq) => conn.query_row(
                &sql,
                params![session.0, session.1.to_slug(), topic, cutoff_ms, seq],
                |row| row.get(0),
            )?,
            None => conn.query_row(
                &sql,
                params![session.0, session.1.to_slug(), topic, cutoff_ms],
                |row| row.get(0),
            )?,
        };
        Ok(n as usize)
    }

    async fn trim_history(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<Trimmed> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        let rows = old_rows(max_seq.is_some());
        let uids = format!("SELECT uid FROM session_history WHERE {rows}");
        let agent = session.0.clone();
        let channel = session.1.to_slug();
        let topic = session.2.clone().unwrap_or_default();
        // Every statement below takes the same five (or four) parameters.
        macro_rules! run {
            ($sql:expr) => {
                match max_seq {
                    Some(seq) => tx.execute($sql, params![agent, channel, topic, cutoff_ms, seq])?,
                    None => tx.execute($sql, params![agent, channel, topic, cutoff_ms])?,
                }
            };
        }
        macro_rules! texts {
            ($sql:expr) => {{
                let mut stmt = tx.prepare($sql)?;
                let found: Vec<String> = match max_seq {
                    Some(seq) => stmt
                        .query_map(params![agent, channel, topic, cutoff_ms, seq], |r| r.get(0))?
                        .collect::<std::result::Result<_, _>>()?,
                    None => stmt
                        .query_map(params![agent, channel, topic, cutoff_ms], |r| r.get(0))?
                        .collect::<std::result::Result<_, _>>()?,
                };
                found
            }};
        }

        let mut trimmed = Trimmed::default();
        for audio in texts!(&format!("SELECT attachment FROM reply_audio WHERE history_uid IN ({uids})")) {
            if let Some(id) = serde_json::from_str::<VizierAttachment>(&audio).ok().as_ref().and_then(upload_id) {
                trimmed.reply_audio.push(id);
            }
        }
        // Explicit, since the cascades only fire with foreign keys enforced.
        run!(&format!("DELETE FROM reply_audio WHERE history_uid IN ({uids})"));
        run!(&format!("DELETE FROM message_reaction WHERE history_uid IN ({uids})"));
        run!(&format!("DELETE FROM platform_message_link WHERE history_uid IN ({uids})"));
        trimmed.messages = run!(&format!("DELETE FROM session_history WHERE {rows}"));
        tx.commit()?;
        Ok(trimmed)
    }

    async fn is_upload_referenced(&self, file_id: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let files: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM session_file WHERE {} = ?1",
                conn.dialect().json_text("data", &["file_id"])
            ),
            params![file_id],
            |row| row.get(0),
        )?;
        if files > 0 {
            return Ok(true);
        }
        if super::upload::is_person_photo(&conn, file_id)? {
            return Ok(true);
        }
        // Ids are random, so the id alone anywhere in a stored value is a use of it.
        let pattern = format!("%{}%", file_id.replace(['%', '_'], ""));
        for sql in [
            "SELECT COUNT(*) FROM reply_audio WHERE attachment LIKE ?1",
            "SELECT COUNT(*) FROM session_history WHERE data LIKE ?1",
            "SELECT COUNT(*) FROM memory_node WHERE content LIKE ?1",
            "SELECT COUNT(*) FROM agent_config WHERE avatar_url LIKE ?1",
        ] {
            let n: i64 = conn.query_row(sql, params![pattern], |row| row.get(0))?;
            if n > 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn delete_task_runs_of(&self, session: &VizierSession) -> Result<usize> {
        let conn = self.conn.lock()?;
        Ok(conn.execute(
            "DELETE FROM task_run WHERE agent_id = ?1 AND session_key = ?2",
            params![session.0, session.to_slug()],
        )?)
    }
}
