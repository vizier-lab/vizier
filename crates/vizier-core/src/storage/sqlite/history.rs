use crate::time::Timestamp;
use crate::storage::sql::{self, OptionalExtension, SqlValue, params};
use anyhow::Result;
use crate::storage::fence::Scope;
use chrono::NaiveDate;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::{
    schema::{
        ClientCallOutcome, ReactionEntry, SessionHistory, SessionHistoryContent, TextAuthor,
        VizierAttachment, VizierAttachmentContent, VizierResponse, VizierResponseContent,
        VizierSession,
    },
    storage::{
        history::{HistoryStorage, SessionMatches, TextMatch, is_non_user_channel},
        sqlite::SqlStorage,
    },
};

/// The only insert into `session_history`, shared by `save_session_history` and
/// `save_checkpoint` so neither can write a row without a `seq`.
///
/// `seq` is assigned by the statement rather than by a caller. On SQLite the
/// read-then-write of `MAX(seq)` is safe because every insert runs under `self.conn.lock()`,
/// and `idx_sh_seq` makes the maximum an index lookup rather than a scan; on PostgreSQL the
/// column is an identity.
fn insert_history_sql(dialect: &dyn sql::Dialect) -> String {
    format!(
        "INSERT INTO session_history \
         (uid, agent_id, channel, topic, timestamp, content_type, data, seq, author, text) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {}, ?8, ?9)",
        dialect.next_sequence_value("session_history", "seq")
    )
}

/// Saves one history entry on the caller's transaction: the row, its artifact references and,
/// in a Workspace, the shared timeline entry, so the three cannot drift. The caller
/// checks the fence and commits. `save_session_history` is this in a transaction of its own;
/// `steer_turns` runs it beside the delete of the message's journal row.
pub(super) fn write_history_entry(
    tx: &sql::Connection,
    session: &VizierSession,
    content: SessionHistoryContent,
) -> Result<String> {
    write_history_entry_at(tx, session, content, crate::time::now())
}

/// One entry at a given time: an imported conversation keeps when each message was written.
pub(super) fn write_history_entry_at(
    tx: &sql::Connection,
    session: &VizierSession,
    content: SessionHistoryContent,
    timestamp: Timestamp,
) -> Result<String> {
    let uid = Uuid::new_v4().to_string();
    let entry = SessionHistory {
        uid: uid.clone(),
        vizier_session: session.clone(),
        content,
        timestamp,
        reactions: vec![],
        seq: None,
    };

    let data = serde_json::to_string(&entry)?;
    let content_type = content_type_discriminant(&entry.content);
    let session_slug = session.to_slug();
    let references: Vec<(String, String)> = entry
        .content
        .attachments()
        .into_iter()
        .filter_map(|attachment| match &attachment.content {
            VizierAttachmentContent::Artifact {
                agent_id,
                artifact_id,
                ..
            } => Some((agent_id.clone(), artifact_id.clone())),
            _ => None,
        })
        .collect();

    tx.execute(
        &insert_history_sql(tx.dialect()),
        params![
            uid,
            session.0,
            session.1.to_slug(),
            session.2,
            entry.timestamp.timestamp_millis(),
            content_type,
            data,
            entry.content.searchable_text().map(|(author, _)| author.as_str()),
            entry.content.searchable_text().map(|(_, text)| text),
        ],
    )?;
    super::upload::link_content(tx, session, &entry.content)?;
    for (agent_id, artifact_id) in references {
        tx.execute(
                "INSERT INTO artifact_reference \
                 (artifact_id, agent_id, kind, target, session_slug, history_uid, channel, topic, bundle, path, label, created_at) \
                 VALUES (?1, ?2, 'message', ?3, ?4, ?5, ?6, ?7, NULL, NULL, ?8, ?9) \
                 ON CONFLICT (artifact_id, kind, target) DO UPDATE SET agent_id = excluded.agent_id, \
                 session_slug = excluded.session_slug, history_uid = excluded.history_uid, \
                 channel = excluded.channel, topic = excluded.topic, bundle = excluded.bundle, \
                 path = excluded.path, label = excluded.label, created_at = excluded.created_at",
                params![
                    artifact_id,
                    agent_id,
                    format!("message:{session_slug}:{uid}"),
                    session_slug,
                    uid,
                    session.1.to_slug(),
                    session.2,
                    session.1.to_slug(),
                    entry.timestamp.timestamp_millis(),
                ],
            )?;
    }
    Ok(uid)
}

/// `(data, seq)` as every ordered read selects it. `seq` lives on the column, not inside the
/// serialized `data` blob, so it has to be read back and set on the deserialized entry.
pub(super) fn history_row(row: &sql::Row) -> sql::Result<(String, Option<i64>)> {
    Ok((row.get(0)?, row.get(1)?))
}

/// Inserts a history row built elsewhere, on the caller's connection or transaction, with the
/// next `seq`. `catch_up` copies a Workspace's messages into an agent's record this way, so the
/// copy and the read position it moves commit together.
pub(super) fn insert_history_entry(
    conn: &sql::Connection,
    session: &VizierSession,
    entry: &SessionHistory,
) -> Result<()> {
    conn.execute(
        &insert_history_sql(conn.dialect()),
        params![
            entry.uid,
            session.0,
            session.1.to_slug(),
            session.2,
            entry.timestamp.timestamp_millis(),
            content_type_discriminant(&entry.content),
            serde_json::to_string(entry)?,
            entry.content.searchable_text().map(|(author, _)| author.as_str()),
            entry.content.searchable_text().map(|(_, text)| text),
        ],
    )?;
    super::upload::link_content(conn, session, &entry.content)
}

pub(super) fn parse_history_row((data, seq): (String, Option<i64>)) -> Option<SessionHistory> {
    let mut entry = serde_json::from_str::<SessionHistory>(&data).ok()?;
    entry.seq = seq;
    Some(entry)
}

/// Fill `available` on every artifact attachment of a page.
/// Read-time only; the stored JSON never carries it. One indexed artifact lookup per
/// attachment, on the connection the history read already holds. The same lookup gives a
/// name saved without an extension the artifact's (`schema::artifact::attachment_filename`),
/// so replies sent before that rule draw as their type too.
pub(super) fn fill_artifact_availability(
    conn: &sql::Connection,
    entries: &mut [SessionHistory],
) -> sql::Result<()> {
    for entry in entries.iter_mut() {
        for attachment in entry.content.attachments_mut() {
            if let VizierAttachmentContent::Artifact {
                agent_id,
                artifact_id,
                available,
            } = &mut attachment.content
            {
                let row = conn
                    .query_row(
                        "SELECT mime_type, source_filename FROM artifact WHERE agent_id = ?1 AND id = ?2",
                        params![agent_id.as_str(), artifact_id.as_str()],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
                    )
                    .optional()?;
                *available = Some(row.is_some());
                if let Some((mime_type, source_filename)) = row {
                    attachment.filename = crate::schema::artifact::attachment_filename(
                        &attachment.filename,
                        &mime_type,
                        source_filename.as_deref(),
                    );
                }
            }
        }
    }
    Ok(())
}

/// Attach each entry's reactions from `message_reaction`, which is their only home: the
/// `data` blob never carries them.
/// One query per 500 entries, so a page of history costs one extra indexed lookup.
pub(super) fn fill_reactions(
    conn: &sql::Connection,
    entries: &mut [SessionHistory],
) -> sql::Result<()> {
    const CHUNK: usize = 500;
    if entries.is_empty() {
        return Ok(());
    }

    let mut by_uid: HashMap<String, Vec<ReactionEntry>> = HashMap::new();
    for chunk in entries.chunks(CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT history_uid, reactor_id, reactor_name, emoji, reactor_kind FROM message_reaction \
             WHERE history_uid IN ({placeholders}) ORDER BY added_at, rowid"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            sql::params_from_iter(chunk.iter().map(|entry| entry.uid.as_str())),
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    ReactionEntry {
                        user_id: row.get(1)?,
                        user_name: row.get(2)?,
                        emoji: row.get(3)?,
                        kind: crate::schema::ReactorKind::from_stored(&row.get::<_, String>(4)?),
                    },
                ))
            },
        )?;
        for row in rows {
            let (uid, reaction) = row?;
            by_uid.entry(uid).or_default().push(reaction);
        }
    }

    for entry in entries.iter_mut() {
        entry.reactions = by_uid.remove(&entry.uid).unwrap_or_default();
    }
    Ok(())
}

/// Fill each `ClientToolCall` entry's `outcome` and `state` from `client_tool_call`, their
/// only home. Costs nothing for a page without calls.
pub(super) fn fill_client_calls(
    conn: &sql::Connection,
    entries: &mut [SessionHistory],
) -> sql::Result<()> {
    const CHUNK: usize = 500;
    let uids: Vec<String> = entries
        .iter()
        .filter(|entry| matches!(entry.content, SessionHistoryContent::ClientToolCall { .. }))
        .map(|entry| entry.uid.clone())
        .collect();
    if uids.is_empty() {
        return Ok(());
    }

    let mut by_uid: HashMap<String, (String, Option<String>, Option<String>)> = HashMap::new();
    for chunk in uids.chunks(CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT history_uid, status, detail, state FROM client_tool_call \
             WHERE history_uid IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(sql::params_from_iter(chunk.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get(1)?, row.get(2)?, row.get(3)?),
            ))
        })?;
        for row in rows {
            let (uid, columns) = row?;
            by_uid.insert(uid, columns);
        }
    }

    let parse = |text: Option<String>| text.and_then(|text| serde_json::from_str(&text).ok());
    for entry in entries.iter_mut() {
        if let SessionHistoryContent::ClientToolCall { outcome, state, .. } = &mut entry.content {
            match by_uid.remove(&entry.uid) {
                Some((status, detail, saved)) => {
                    *outcome = Some(ClientCallOutcome::from_columns(&status, parse(detail)));
                    *state = parse(saved);
                }
                // A call whose row was never written (its save failed) has no outcome to show.
                None => {
                    *outcome = None;
                    *state = None;
                }
            }
        }
    }
    Ok(())
}

/// Fill each `QuestionSet` entry's `state`, `answers` and `answerer` from `question_set`, their
/// only home. Costs nothing for a page without
/// questions, and is what makes a pending card answerable after a reload or a restart: nothing
/// about a live set is held in memory.
pub(super) fn fill_question_sets(
    conn: &sql::Connection,
    entries: &mut [SessionHistory],
) -> sql::Result<()> {
    const CHUNK: usize = 500;
    // Keyed by the set's own id, which the entry carries: the entry's `uid` is the history row's
    // and is not the set's.
    let set_ids: Vec<String> = entries
        .iter()
        .filter_map(|entry| match &entry.content {
            SessionHistoryContent::QuestionSet { set_id, .. } => Some(set_id.clone()),
            _ => None,
        })
        .collect();
    if set_ids.is_empty() {
        return Ok(());
    }

    let mut by_id: HashMap<String, (String, Option<String>, Option<String>)> = HashMap::new();
    for chunk in set_ids.chunks(CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT set_id, state, answers, answerer FROM question_set \
             WHERE set_id IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(sql::params_from_iter(chunk.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get(1)?, row.get(2)?, row.get(3)?),
            ))
        })?;
        for row in rows {
            let (set_id, columns) = row?;
            by_id.insert(set_id, columns);
        }
    }

    let parse = |text: Option<String>| text.and_then(|text| serde_json::from_str(&text).ok());
    for entry in entries.iter_mut() {
        if let SessionHistoryContent::QuestionSet {
            set_id,
            state,
            answers,
            answerer,
            ..
        } = &mut entry.content
        {
            match by_id.get(set_id.as_str()).cloned() {
                Some((stored, recorded, who)) => {
                    *state = crate::questions::model::QuestionState::from_stored(&stored);
                    *answers = parse(recorded);
                    *answerer = who;
                }
                // A set whose row was never written (its save failed) has no state to show.
                None => {
                    *state = crate::questions::model::QuestionState::Withdrawn;
                    *answers = None;
                    *answerer = None;
                }
            }
        }
    }
    Ok(())
}

/// Fill each `UiPage` entry's verification from `ui_page_version` (`specs/063-html-generative-ui`
/// R5). A version whose row is gone (its conversation was deleted mid-read) reads as `null`.
pub(super) fn fill_ui_pages(conn: &sql::Connection, entries: &mut [SessionHistory]) -> sql::Result<()> {
    let wanted: Vec<(String, i64)> = entries
        .iter()
        .filter_map(|entry| match &entry.content {
            SessionHistoryContent::UiPage { page_id, version, .. } => {
                Some((page_id.clone(), *version as i64))
            }
            _ => None,
        })
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut by_key: HashMap<(String, i64), serde_json::Value> = HashMap::new();
    for (page_id, version) in &wanted {
        let rows = conn.query_all(
            "SELECT verification FROM ui_page_version WHERE page_id = ?1 AND version = ?2",
            sql::params![page_id, version],
        )?;
        if let Some(row) = rows.first() {
            let text: String = row.get(0)?;
            if let Ok(value) = serde_json::from_str(&text) {
                by_key.insert((page_id.clone(), *version), value);
            }
        }
    }
    for entry in entries.iter_mut() {
        if let SessionHistoryContent::UiPage { page_id, version, verification, .. } = &mut entry.content {
            *verification = by_key.get(&(page_id.clone(), *version as i64)).cloned();
        }
    }
    Ok(())
}

/// A live voice reply's recording: a `Message` reply with a `reply_audio` row reads as
/// the `AudioReply` it was heard as, its text as the transcript. The history row itself is never
/// rewritten, so deleting the recording's row gives the plain reply back.
pub(super) fn fill_reply_audio(
    conn: &sql::Connection,
    entries: &mut [SessionHistory],
) -> sql::Result<()> {
    let wanted: Vec<String> = entries
        .iter()
        .filter(|entry| {
            matches!(
                &entry.content,
                SessionHistoryContent::Response(VizierResponse {
                    content: VizierResponseContent::Message { .. },
                    ..
                })
            )
        })
        .map(|entry| entry.uid.clone())
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut by_uid: HashMap<String, VizierAttachment> = HashMap::new();
    for chunk in wanted.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let rows = conn.query_all(
            &format!("SELECT history_uid, attachment FROM reply_audio WHERE history_uid IN ({placeholders})"),
            sql::params_from_iter(chunk.iter().map(String::as_str)),
        )?;
        for row in rows {
            let uid: String = row.get(0)?;
            let text: String = row.get(1)?;
            if let Ok(audio) = serde_json::from_str::<VizierAttachment>(&text) {
                by_uid.insert(uid, audio);
            }
        }
    }
    for entry in entries.iter_mut() {
        let Some(audio) = by_uid.remove(&entry.uid) else {
            continue;
        };
        if let SessionHistoryContent::Response(response) = &mut entry.content
            && let VizierResponseContent::Message { content, stats } = &response.content
        {
            response.content = VizierResponseContent::AudioReply(audio, Some(content.clone()), stats.clone());
        }
    }
    Ok(())
}

/// The sort key every in-Rust re-sort of history uses.
///
/// Keying on `timestamp` alone is the actual ordering defect: `sort_by_key` is a **stable**
/// sort, so for every tie group it preserves the order SQLite handed it — which for a
/// `DESC` query is backwards. The `ORDER BY` tie-break and this key have to change together
/// (`specs/010-webui-reasoning-display/contracts/history-api.md` H6).
pub(super) fn history_order_key(entry: &SessionHistory) -> (Timestamp, Option<i64>) {
    (entry.timestamp, entry.seq)
}

fn content_type_discriminant(content: &SessionHistoryContent) -> &'static str {
    match content {
        SessionHistoryContent::Request(_) => "Request",
        SessionHistoryContent::Response(_) => "Response",
        SessionHistoryContent::AssistantMessage(_) => "AssistantMessage",
        SessionHistoryContent::Reasoning { .. } => "Reasoning",
        SessionHistoryContent::ToolCall { .. } => "ToolCall",
        SessionHistoryContent::ToolResult { .. } => "ToolResult",
        SessionHistoryContent::Checkpoint(_) => "Checkpoint",
        SessionHistoryContent::Command(_) => "Command",
        SessionHistoryContent::ClientToolCall { .. } => "ClientToolCall",
        SessionHistoryContent::Recall { .. } => "Recall",
        SessionHistoryContent::QuestionSet { .. } => "QuestionSet",
        SessionHistoryContent::SensitiveAsk { .. } => "SensitiveAsk",
        SessionHistoryContent::UiPage { .. } => "UiPage",
    }
}

impl SqlStorage {
    /// One session's history between two cursors, oldest first and filled for reading:
    /// from `from` (inclusive) up to `before` (exclusive), each an exact entry when its `seq`
    /// is given. With `limit`, the newest `limit` entries in that range.
    fn list_history_between(
        &self,
        session: VizierSession,
        from: Option<(Timestamp, Option<i64>)>,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<SessionHistory>> {
        let conn = self.conn.lock()?;
        let mut sql = "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2"
            .to_string();
        let mut params: Vec<Box<dyn sql::ToSql>> =
            vec![Box::new(session.0.clone()), Box::new(session.1.to_slug())];

        if let Some(ref topic) = session.2 {
            params.push(Box::new(topic.clone()));
            sql.push_str(&format!(" AND topic = ?{}", params.len()));
        } else {
            sql.push_str(" AND topic IS NULL");
        }

        // `before` alone can split a tie group across a page boundary; with `before_seq` the
        // cursor addresses one exact entry. Passing only `before` keeps today's behaviour.
        if let Some(before_dt) = before {
            params.push(Box::new(before_dt.timestamp_millis()));
            let at = params.len();
            match before_seq {
                Some(seq) => {
                    params.push(Box::new(seq));
                    sql.push_str(&format!(
                        " AND (timestamp < ?{at} OR (timestamp = ?{at} AND seq < ?{}))",
                        params.len()
                    ));
                }
                None => sql.push_str(&format!(" AND timestamp < ?{at}")),
            }
        }
        // The lower bound is inclusive, and an entry saved before `seq` existed (NULL) at the
        // bound's millisecond is kept rather than lost between two reads.
        if let Some((from_dt, from_seq)) = from {
            params.push(Box::new(from_dt.timestamp_millis()));
            let at = params.len();
            match from_seq {
                Some(seq) => {
                    params.push(Box::new(seq));
                    sql.push_str(&format!(
                        " AND (timestamp > ?{at} OR (timestamp = ?{at} AND (seq IS NULL OR seq >= ?{})))",
                        params.len()
                    ));
                }
                None => sql.push_str(&format!(" AND timestamp >= ?{at}")),
            }
        }
        sql.push_str(" ORDER BY timestamp DESC, seq DESC");
        if let Some(limit_val) = limit {
            params.push(Box::new(limit_val as i64));
            sql.push_str(&format!(" LIMIT ?{}", params.len()));
        }

        let mut stmt = conn.prepare(&sql)?;
        let mut list: Vec<SessionHistory> = stmt
            .query_map(sql::params_from_iter(params.iter()), history_row)?
            .filter_map(|r| r.ok())
            .filter_map(parse_history_row)
            .collect();

        list.sort_by_key(history_order_key);
        fill_reactions(&conn, &mut list)?;
        fill_artifact_availability(&conn, &mut list)?;
        fill_client_calls(&conn, &mut list)?;
        fill_question_sets(&conn, &mut list)?;
        fill_ui_pages(&conn, &mut list)?;
        fill_reply_audio(&conn, &mut list)?;
        Ok(list)
    }
}

#[async_trait::async_trait]
impl HistoryStorage for SqlStorage {
    async fn history_text_pending(&self) -> Result<bool> {
        crate::storage::migrations::history_text_fill::pending(&self.conn)
    }

    async fn count_text_matches(
        &self,
        agent_ids: &[String],
        words: &[String],
    ) -> Result<Vec<SessionMatches>> {
        if agent_ids.is_empty() || words.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock()?;
        let places = (2..agent_ids.len() + 2)
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT h.agent_id, h.channel, h.topic, COUNT(*) FROM session_history h \
             WHERE {} AND h.agent_id IN ({places}) GROUP BY h.agent_id, h.channel, h.topic",
            conn.dialect().text_match("h", 1)
        );
        let mut values = vec![SqlValue::Text(conn.dialect().text_query(words))];
        values.extend(agent_ids.iter().map(|a| SqlValue::Text(a.clone())));
        let rows = conn.query_all(&sql, values)?;
        rows.iter()
            .map(|row| {
                Ok(SessionMatches {
                    agent_id: row.get(0)?,
                    channel: row.get(1)?,
                    topic: row.get(2)?,
                    count: row.get(3)?,
                })
            })
            .collect()
    }

    async fn text_matches(
        &self,
        sessions: &[SessionMatches],
        words: &[String],
        limit: usize,
    ) -> Result<Vec<TextMatch>> {
        // Conversations per statement, well inside both backends' parameter limits.
        const CHUNK: usize = 200;
        if sessions.is_empty() || words.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock()?;
        let mut found: Vec<(i64, TextMatch)> = Vec::new();
        for chunk in sessions.chunks(CHUNK) {
            let mut values = vec![SqlValue::Text(conn.dialect().text_query(words))];
            let places: Vec<String> = chunk
                .iter()
                .map(|session| {
                    let n = values.len();
                    values.push(SqlValue::Text(session.agent_id.clone()));
                    values.push(SqlValue::Text(session.channel.clone()));
                    let topic = match &session.topic {
                        Some(topic) => {
                            values.push(SqlValue::Text(topic.clone()));
                            format!("h.topic = ?{}", n + 3)
                        }
                        None => "h.topic IS NULL".to_string(),
                    };
                    format!("(h.agent_id = ?{} AND h.channel = ?{} AND {topic})", n + 1, n + 2)
                })
                .collect();
            let sql = format!(
                "SELECT h.uid, h.agent_id, h.channel, h.topic, h.timestamp, h.author, h.text \
                 FROM session_history h WHERE {} AND ({}) \
                 ORDER BY h.timestamp DESC, h.seq DESC LIMIT {limit}",
                conn.dialect().text_match("h", 1),
                places.join(" OR ")
            );
            for row in conn.query_all(&sql, values)? {
                let millis: i64 = row.get(4)?;
                let author: String = row.get(5)?;
                let (Some(at), Some(author)) =
                    (crate::time::from_millis_opt(millis), TextAuthor::parse(&author))
                else {
                    continue;
                };
                found.push((
                    millis,
                    TextMatch {
                        uid: row.get(0)?,
                        agent_id: row.get(1)?,
                        channel: row.get(2)?,
                        topic: row.get(3)?,
                        at,
                        author,
                        text: row.get(6)?,
                    },
                ));
            }
        }
        found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        found.truncate(limit);
        Ok(found.into_iter().map(|(_, m)| m).collect())
    }

    async fn last_activity_by_agent(
        &self,
    ) -> anyhow::Result<std::collections::HashMap<String, Timestamp>> {
        let conn = self.conn.lock()?;
        let mut stmt =
            conn.prepare("SELECT agent_id, MAX(timestamp) FROM session_history GROUP BY agent_id")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .filter_map(|r| r.ok())
            .filter_map(|(id, ms)| crate::time::from_millis_opt(ms).map(|t| (id, t)))
            .collect();
        Ok(rows)
    }

    async fn save_session_history(
        &self,
        session: VizierSession,
        content: SessionHistoryContent,
    ) -> Result<String> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        super::fence::check_fence(&tx, &self.fences, &Scope::Agent(session.0.clone()))?;
        let uid = write_history_entry(&tx, &session, content)?;
        tx.commit()?;
        Ok(uid)
    }

    async fn import_session_history(
        &self,
        session: VizierSession,
        entries: Vec<(Timestamp, SessionHistoryContent)>,
    ) -> Result<Vec<String>> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        let mut uids = Vec::with_capacity(entries.len());
        for (at, content) in entries {
            uids.push(write_history_entry_at(&tx, &session, content, at)?);
        }
        tx.commit()?;
        Ok(uids)
    }

    async fn get_session_history_entry(
        &self,
        session: &VizierSession,
        uid: &str,
    ) -> Result<Option<SessionHistory>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2 AND uid = ?3",
        )?;
        let row = stmt
            .query_map(
                params![session.0.as_str(), session.1.to_slug(), uid],
                history_row,
            )?
            .filter_map(|r| r.ok())
            .find_map(parse_history_row);
        Ok(row)
    }

    async fn list_session_history(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<SessionHistory>> {
        self.list_history_between(session, None, before, before_seq, limit)
    }

    async fn list_session_history_from(
        &self,
        session: VizierSession,
        from: Timestamp,
        from_seq: Option<i64>,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
    ) -> Result<Vec<SessionHistory>> {
        self.list_history_between(session, Some((from, from_seq)), before, before_seq, None)
    }

    async fn list_session_exchanges(&self, session: VizierSession) -> Result<Vec<SessionHistory>> {
        let conn = self.conn.lock()?;
        let mut sql = "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2 AND content_type IN ('Request', 'Response')"
            .to_string();
        let mut params: Vec<Box<dyn sql::ToSql>> =
            vec![Box::new(session.0.clone()), Box::new(session.1.to_slug())];
        match session.2 {
            Some(ref topic) => {
                sql.push_str(" AND topic = ?3");
                params.push(Box::new(topic.clone()));
            }
            None => sql.push_str(" AND topic IS NULL"),
        }
        let mut stmt = conn.prepare(&sql)?;
        let mut list: Vec<SessionHistory> = stmt
            .query_map(sql::params_from_iter(params.iter()), history_row)?
            .filter_map(|r| r.ok())
            .filter_map(parse_history_row)
            .collect();
        list.sort_by_key(history_order_key);
        Ok(list)
    }

    async fn list_session_by_time_window(
        &self,
        session: VizierSession,
        start_datetime: Option<Timestamp>,
        end_datetime: Option<Timestamp>,
    ) -> Result<Vec<SessionHistory>> {
        let conn = self.conn.lock()?;
        let mut sql = "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2"
            .to_string();
        let mut params: Vec<Box<dyn sql::ToSql>> =
            vec![Box::new(session.0.clone()), Box::new(session.1.to_slug())];
        let mut param_idx = 3;

        if session.2.is_some() {
            sql.push_str(&format!(" AND topic = ?{}", param_idx));
            params.push(Box::new(session.2.clone()));
            param_idx += 1;
        } else {
            sql.push_str(" AND topic IS NULL");
        }

        if let Some(start) = start_datetime {
            sql.push_str(&format!(" AND timestamp >= ?{}", param_idx));
            params.push(Box::new(start.timestamp_millis()));
            param_idx += 1;
        }
        if let Some(end) = end_datetime {
            sql.push_str(&format!(" AND timestamp <= ?{}", param_idx));
            params.push(Box::new(end.timestamp_millis()));
        }
        sql.push_str(" ORDER BY timestamp DESC, seq DESC");

        let mut stmt = conn.prepare(&sql)?;
        let mut list: Vec<SessionHistory> = stmt
            .query_map(sql::params_from_iter(params.iter()), history_row)?
            .filter_map(|r| r.ok())
            .filter_map(parse_history_row)
            .collect();

        list.sort_by_key(history_order_key);
        fill_reactions(&conn, &mut list)?;
        fill_artifact_availability(&conn, &mut list)?;
        fill_client_calls(&conn, &mut list)?;
        fill_question_sets(&conn, &mut list)?;
        fill_ui_pages(&conn, &mut list)?;
        fill_reply_audio(&conn, &mut list)?;
        Ok(list)
    }

    async fn list_session_history_for_learning(
        &self,
        session: &VizierSession,
        after_seq: Option<i64>,
        since: Option<Timestamp>,
    ) -> Result<(i64, Vec<SessionHistory>)> {
        let conn = self.conn.lock()?;
        // A conversation without a topic is stored with a NULL one.
        let of_session = "agent_id = ?1 AND channel = ?2 AND topic IS NOT DISTINCT FROM ?3";
        let (agent_id, channel) = (session.0.clone(), session.1.to_slug());
        // Reflection turned off and on again starts from when it was turned on.
        let written_before: i64 = match since {
            Some(since) => conn.query_row(
                &format!(
                    "SELECT COALESCE(MAX(seq), 0) FROM session_history \
                     WHERE {of_session} AND timestamp <= ?4"
                ),
                params![agent_id, channel, session.2, since.timestamp_millis()],
                |row| row.get(0),
            )?,
            None => 0,
        };
        let after = after_seq.unwrap_or(0).max(written_before);
        let from: i64 = conn.query_row(
            &format!(
                "SELECT COALESCE(MAX(seq), 0) FROM session_history \
                 WHERE {of_session} AND content_type = 'Checkpoint' AND seq <= ?4"
            ),
            params![agent_id, channel, session.2, after],
            |row| row.get(0),
        )?;
        // Entries older than `seq` itself have none; they sort first, as they were written first.
        let mut stmt = conn.prepare(&format!(
            "SELECT data, seq FROM session_history \
             WHERE {of_session} AND COALESCE(seq, 0) >= ?4 \
             ORDER BY COALESCE(seq, 0), timestamp"
        ))?;
        let rows = stmt
            .query_map(params![agent_id, channel, session.2, from], history_row)?
            .filter_map(|r| r.ok())
            .filter_map(parse_history_row)
            .collect();
        Ok((after, rows))
    }

    async fn list_session_history_until_checkpoint(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
    ) -> Result<(Vec<SessionHistory>, Option<String>)> {
        let conn = self.conn.lock()?;

        // Find latest checkpoint
        let mut cp_sql = "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2 AND content_type = 'Checkpoint'".to_string();
        let mut cp_params: Vec<Box<dyn sql::ToSql>> =
            vec![Box::new(session.0.clone()), Box::new(session.1.to_slug())];
        let mut cp_param_idx = 3;

        if session.2.is_some() {
            cp_sql.push_str(&format!(" AND topic = ?{}", cp_param_idx));
            cp_params.push(Box::new(session.2.clone()));
            cp_param_idx += 1;
        } else {
            cp_sql.push_str(" AND topic IS NULL");
        }

        if let Some(before) = before {
            cp_sql.push_str(&format!(" AND timestamp < ?{}", cp_param_idx));
            cp_params.push(Box::new(before.timestamp_millis()));
        }
        cp_sql.push_str(" ORDER BY timestamp DESC, seq DESC LIMIT 1");

        let checkpoint = {
            let mut stmt = conn.prepare(&cp_sql)?;
            let rows: Vec<SessionHistory> = stmt
                .query_map(sql::params_from_iter(cp_params.iter()), history_row)?
                .filter_map(|r| r.ok())
                .filter_map(parse_history_row)
                .collect();
            rows.into_iter().next()
        };

        let (checkpoint_timestamp, handover) = if let Some(ref cp) = checkpoint {
            let handover = match &cp.content {
                SessionHistoryContent::Checkpoint(h) => h.clone(),
                _ => None,
            };
            (Some(cp.timestamp), handover)
        } else {
            (None, None)
        };

        // Get history after checkpoint
        let mut hist_sql =
            "SELECT data, seq FROM session_history WHERE agent_id = ?1 AND channel = ?2"
                .to_string();
        let mut hist_params: Vec<Box<dyn sql::ToSql>> =
            vec![Box::new(session.0.clone()), Box::new(session.1.to_slug())];
        let mut param_idx = 3;

        if session.2.is_some() {
            hist_sql.push_str(&format!(" AND topic = ?{}", param_idx));
            hist_params.push(Box::new(session.2.clone()));
            param_idx += 1;
        } else {
            hist_sql.push_str(" AND topic IS NULL");
        }

        if let Some(cp_ts) = checkpoint_timestamp {
            hist_sql.push_str(&format!(" AND timestamp > ?{}", param_idx));
            hist_params.push(Box::new(cp_ts.timestamp_millis()));
            param_idx += 1;
        }
        if let Some(before_dt) = before {
            hist_sql.push_str(&format!(" AND timestamp < ?{}", param_idx));
            hist_params.push(Box::new(before_dt.timestamp_millis()));
        }
        hist_sql.push_str(" ORDER BY timestamp ASC, seq ASC");

        let mut stmt = conn.prepare(&hist_sql)?;
        let mut history: Vec<SessionHistory> = stmt
            .query_map(sql::params_from_iter(hist_params.iter()), history_row)?
            .filter_map(|r| r.ok())
            .filter_map(parse_history_row)
            .collect();
        drop(stmt);
        fill_reactions(&conn, &mut history)?;
        fill_artifact_availability(&conn, &mut history)?;
        fill_client_calls(&conn, &mut history)?;
        fill_question_sets(&conn, &mut history)?;
        fill_ui_pages(&conn, &mut history)?;
        fill_reply_audio(&conn, &mut history)?;

        Ok((history, handover))
    }

    async fn save_checkpoint(
        &self,
        session: VizierSession,
        handover: Option<String>,
    ) -> Result<SessionHistory> {
        let uid = Uuid::new_v4().to_string();
        let entry = SessionHistory {
            uid: uid.clone(),
            vizier_session: session.clone(),
            content: SessionHistoryContent::Checkpoint(handover),
            timestamp: crate::time::now(),
            reactions: vec![],
            seq: None,
        };

        let data = serde_json::to_string(&entry)?;
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        super::fence::check_fence(&tx, &self.fences, &Scope::Agent(session.0.clone()))?;
        tx.execute(
            &insert_history_sql(tx.dialect()),
            params![
                uid,
                session.0,
                session.1.to_slug(),
                session.2,
                entry.timestamp.timestamp_millis(),
                "Checkpoint",
                data,
                None::<&str>,
                None::<&str>,
            ],
        )?;
        tx.commit()?;
        Ok(entry)
    }

    async fn count_session_requests(&self, session: VizierSession) -> Result<usize> {
        let conn = self.conn.lock()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_history \
             WHERE agent_id = ?1 AND channel = ?2 AND topic IS NOT DISTINCT FROM ?3 \
             AND content_type = 'Request'",
            params![session.0, session.1.to_slug(), session.2],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::sql::SqlStore;
    use rusqlite::Connection;

    use super::*;
    use crate::schema::{VizierChannelId, VizierRequest, VizierRequestContent};

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::tests_support::test_store(|| {
            let conn = Connection::open_in_memory().unwrap();
            crate::storage::sqlite::init_artifact_schema(&conn).unwrap();
            crate::storage::sqlite::init_history_schema(&conn).unwrap();
            crate::storage::sqlite::init_reaction_schema(&conn).unwrap();
            crate::storage::sqlite::init_client_call_schema(&conn).unwrap();
            SqlStore::sqlite(conn)
        });
        let storage = SqlStorage::new(
            store,
        );
        (storage, dir)
    }

    fn session() -> VizierSession {
        VizierSession(
            "agent-1".to_string(),
            VizierChannelId::HTTP("someone".to_string(), "webui".to_string()),
            Some("General".to_string()),
        )
    }

    /// A `Request` carrying `text`, so an entry is identifiable in the order it comes back.
    fn request(text: &str) -> SessionHistoryContent {
        SessionHistoryContent::Request(VizierRequest {
            timestamp: crate::time::now(),
            user: "someone".to_string(),
            content: VizierRequestContent::Chat(text.to_string()),
            platform_message_id: None,
            metadata: serde_json::Value::Null,
            attachments: vec![],
            expect_audio_reply: None,
            scheduled_task: None,
            background_depth: 0,
            ..Default::default()
        })
    }

    fn prompts(entries: &[SessionHistory]) -> Vec<String> {
        entries
            .iter()
            .filter_map(|entry| match &entry.content {
                SessionHistoryContent::Request(req) => match &req.content {
                    VizierRequestContent::Chat(text) => Some(text.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Flatten every entry into the one instant they would realistically share, which is
    /// the condition `seq` exists to disambiguate. `crate::time::now()` cannot be made to collide on
    /// demand, so the collision is created rather than waited for.
    ///
    /// Both copies of the timestamp have to be flattened. SQLite orders by the `timestamp`
    /// **column**, written at millisecond resolution; the in-Rust re-sort reads
    /// `SessionHistory::timestamp` out of the serialized `data` blob, which keeps
    /// nanoseconds. Collapsing only the column would leave the blob's nanoseconds to order
    /// the entries by accident and the test would pass against the defect.
    fn collapse_timestamps(storage: &SqlStorage) {
        let conn = storage.conn.lock().unwrap();
        conn.execute_batch(if crate::tests_support::testing_postgres() {
            "UPDATE session_history
                SET timestamp = 1700000000000,
                    data = jsonb_set(data::jsonb, '{timestamp}', '\"2023-11-14T22:13:20Z\"')::text;"
        } else {
            "UPDATE session_history
                SET timestamp = 1700000000000,
                    data = json_set(data, '$.timestamp', '2023-11-14T22:13:20Z');"
        })
        .unwrap();
    }

    /// Every row's `seq`, in insertion order (SQLite's rowid; PostgreSQL's `seq` is itself the
    /// insertion order).
    fn seqs(storage: &SqlStorage) -> Vec<Option<i64>> {
        let conn = storage.conn.lock().unwrap();
        let order = if crate::tests_support::testing_postgres() {
            "seq"
        } else {
            "rowid"
        };
        let mut stmt = conn
            .prepare(&format!("SELECT seq FROM session_history ORDER BY {order}"))
            .unwrap();
        let rows = stmt
            .query_map([], |row| row.get::<_, Option<i64>>(0))
            .unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    /// H1, H5, SC-002.
    #[tokio::test]
    async fn seq_is_strictly_increasing_and_orders_entries_sharing_a_timestamp() {
        let (storage, _dir) = setup();
        let expected: Vec<String> = (0..25).map(|i| format!("entry {i}")).collect();

        for text in &expected {
            storage
                .save_session_history(session(), request(text))
                .await
                .unwrap();
        }

        // H1: every entry got a position, and no two share one.
        let assigned = seqs(&storage);
        let positions: Vec<i64> = assigned.iter().map(|s| s.expect("seq assigned")).collect();
        assert_eq!(positions, (1..=25).collect::<Vec<i64>>());

        // H5: with every timestamp identical, insertion order still comes back.
        collapse_timestamps(&storage);
        for _ in 0..20 {
            let list = storage
                .list_session_history(session(), None, None, None)
                .await
                .unwrap();
            assert_eq!(prompts(&list), expected);
        }
    }

    /// The prompt ruler's two reads: the requests without the entries between them, and a jump back to an older entry
    /// that returns everything between it and the oldest page held, with no gap.
    #[tokio::test]
    async fn exchanges_alone_and_a_range_back_to_one_entry() {
        let (storage, _dir) = setup();
        for i in 0..8 {
            storage.save_session_history(session(), request(&format!("p{i}"))).await.unwrap();
            storage
                .save_session_history(session(), SessionHistoryContent::Command("checkpoint".into()))
                .await
                .unwrap();
        }
        // One millisecond for all of them: only `seq` tells them apart.
        collapse_timestamps(&storage);

        let requests = storage.list_session_exchanges(session()).await.unwrap();
        assert_eq!(prompts(&requests), (0..8).map(|i| format!("p{i}")).collect::<Vec<_>>());
        assert!(requests.iter().all(|e| matches!(e.content, SessionHistoryContent::Request(_))));

        let (from, before) = (&requests[2], &requests[6]);
        let range = storage
            .list_session_history_from(session(), from.timestamp, from.seq, Some(before.timestamp), before.seq)
            .await
            .unwrap();
        assert_eq!(prompts(&range), vec!["p2", "p3", "p4", "p5"]);
        // The commands after p2..p5 come with them; the one after p6's predecessor is the last.
        assert_eq!(range.len(), 8);
        assert_eq!(range.first().map(|e| &e.uid), Some(&from.uid));
    }

    /// H7, H8, FR-007, FR-008, SC-004.
    #[tokio::test]
    async fn entries_recorded_before_seq_existed_still_load_and_do_not_disturb_the_rest() {
        let (storage, _dir) = setup();

        // Three entries as a previous build would have left them: no ordering position.
        for text in ["old a", "old b", "old c"] {
            storage
                .save_session_history(session(), request(text))
                .await
                .unwrap();
        }
        {
            let conn = storage.conn.lock().unwrap();
            conn.execute_batch("UPDATE session_history SET seq = NULL;")
                .unwrap();
        }

        for text in ["new a", "new b", "new c"] {
            storage
                .save_session_history(session(), request(text))
                .await
                .unwrap();
        }
        collapse_timestamps(&storage);

        assert_eq!(
            seqs(&storage),
            vec![None, None, None, Some(1), Some(2), Some(3)],
            "a pre-existing row keeps a NULL position and a new one starts the counter over"
        );

        // H8: the read succeeds over the mix, and every entry is returned.
        let list = storage
            .list_session_history(session(), None, None, None)
            .await
            .unwrap();
        let returned = prompts(&list);
        assert_eq!(returned.len(), 6);

        // H8: the entries that do carry a position are in it, relative to each other.
        let ordered: Vec<&String> = returned
            .iter()
            .filter(|text| text.starts_with("new "))
            .collect();
        assert_eq!(ordered, vec!["new a", "new b", "new c"]);

        // H7: the NULL group is returned, in whatever order — only that it is all there.
        let mut legacy: Vec<&String> = returned
            .iter()
            .filter(|text| text.starts_with("old "))
            .collect();
        legacy.sort();
        assert_eq!(legacy, vec!["old a", "old b", "old c"]);
    }

    /// H5 on the path that feeds the agent's own replay context. It has no in-Rust re-sort
    /// at all, so its order is whatever SQLite returns — which is why the `ORDER BY`
    /// tie-break matters here even more than in the read the WebUI uses.
    #[tokio::test]
    async fn the_replay_read_is_ordered_when_entries_share_a_timestamp() {
        let (storage, _dir) = setup();
        let expected: Vec<String> = (0..25).map(|i| format!("entry {i}")).collect();

        for text in &expected {
            storage
                .save_session_history(session(), request(text))
                .await
                .unwrap();
        }
        collapse_timestamps(&storage);

        for _ in 0..20 {
            let (history, handover) = storage
                .list_session_history_until_checkpoint(session(), None)
                .await
                .unwrap();
            assert_eq!(handover, None);
            assert_eq!(prompts(&history), expected);
        }
    }
    /// The upgrade path (quickstart step 1, research D2). A database created by the previous
    /// build has `session_history` without `seq`, and `CREATE TABLE IF NOT EXISTS` will not
    /// add it — so opening it has to `ALTER`, exactly once, without disturbing what is there.
    #[test]
    fn an_existing_database_gains_the_column_without_losing_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("vizier.db");

        // The table exactly as the previous build left it, with one row in it.
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE session_history (
                    uid TEXT PRIMARY KEY,
                    agent_id TEXT NOT NULL,
                    channel TEXT NOT NULL,
                    topic TEXT,
                    timestamp INTEGER NOT NULL,
                    content_type TEXT NOT NULL,
                    data TEXT NOT NULL
                );
                INSERT INTO session_history
                    VALUES ('old-1', 'a', 'http__someone__webui', 'General', 1, 'Request', '{}');",
            )
            .unwrap();
        }

        // Opening it twice: the first adds the column, the second must be a no-op rather
        // than a duplicate-column error.
        for _ in 0..2 {
            let conn = Connection::open(&db).unwrap();
            crate::storage::sqlite::init_history_schema(&conn)
                .expect("opening an upgraded database must not fail");
        }

        let conn = Connection::open(&db).unwrap();

        let seq_columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('session_history') WHERE name = 'seq'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(seq_columns, 1, "the column was added exactly once");

        let (uid, seq): (String, Option<i64>) = conn
            .query_row("SELECT uid, seq FROM session_history", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(uid, "old-1", "the pre-existing row is still there");
        assert_eq!(
            seq, None,
            "and keeps a NULL position — there is no backfill"
        );

        // A row written after the upgrade gets a position, starting from one.
        conn.execute(
            &insert_history_sql(&crate::storage::sql::SqliteDialect),
            rusqlite::params![
                "new-1",
                "a",
                "http__someone__webui",
                "General",
                2,
                "Request",
                "{}",
                None::<String>,
                None::<String>
            ],
        )
        .unwrap();
        let seq: Option<i64> = conn
            .query_row(
                "SELECT seq FROM session_history WHERE uid = 'new-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(seq, Some(1));
    }

    /// The session title is generated once a conversation has enough requests; the count
    /// comes from storage so it survives a restart (#49).
    #[tokio::test]
    async fn count_session_requests_counts_only_that_sessions_requests() {
        let (storage, _dir) = setup();
        let other_topic = VizierSession(session().0, session().1, Some("Other".to_string()));
        let no_topic = VizierSession(session().0, session().1, None);

        for text in ["one", "two", "three"] {
            storage
                .save_session_history(session(), request(text))
                .await
                .unwrap();
        }
        storage
            .save_session_history(
                session(),
                SessionHistoryContent::Command("abort".to_string()),
            )
            .await
            .unwrap();
        storage
            .save_checkpoint(session(), Some("handover".to_string()))
            .await
            .unwrap();
        storage
            .save_session_history(session(), request("after checkpoint"))
            .await
            .unwrap();
        storage
            .save_session_history(other_topic.clone(), request("elsewhere"))
            .await
            .unwrap();
        storage
            .save_session_history(no_topic.clone(), request("no topic"))
            .await
            .unwrap();

        assert_eq!(storage.count_session_requests(session()).await.unwrap(), 4);
        assert_eq!(
            storage.count_session_requests(other_topic).await.unwrap(),
            1
        );
        assert_eq!(storage.count_session_requests(no_topic).await.unwrap(), 1);
    }

    /// A client tool call reads back with the outcome and state recorded after it was saved,
    /// and neither is ever written into the blob.
    #[tokio::test]
    async fn a_client_tool_call_reads_back_with_its_outcome_and_state() {
        use crate::storage::client_call::ClientCallStorage;

        let (storage, _dir) = setup();
        let uid = storage
            .save_session_history(
                session(),
                SessionHistoryContent::ClientToolCall {
                    name: "palette_pick_color".into(),
                    category: "palette".into(),
                    tool: "pick_color".into(),
                    arguments: serde_json::json!({ "prompt": "header" }),
                    outcome: None,
                    state: None,
                },
            )
            .await
            .unwrap();
        storage.open_client_call(&uid, &session()).await.unwrap();

        async fn read(
            storage: &SqlStorage,
            uid: &str,
        ) -> (Option<ClientCallOutcome>, Option<serde_json::Value>) {
            let history = storage
                .list_session_history(session(), None, None, None)
                .await
                .unwrap();
            match history.into_iter().find(|e| e.uid == uid).unwrap().content {
                SessionHistoryContent::ClientToolCall { outcome, state, .. } => (outcome, state),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(
            read(&storage, &uid).await,
            (Some(ClientCallOutcome::Pending), None)
        );

        let ok = ClientCallOutcome::Ok {
            result: serde_json::json!({ "hex": "#3366ff" }),
        };
        storage.finish_client_call(&uid, &ok).await.unwrap();
        storage
            .save_client_call_state(&uid, &serde_json::json!({ "n": 3 }))
            .await
            .unwrap();
        assert_eq!(
            read(&storage, &uid).await,
            (Some(ok), Some(serde_json::json!({ "n": 3 })))
        );

        let blob: String = storage
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT data FROM session_history WHERE uid = ?1",
                [&uid],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !blob.contains("outcome") && !blob.contains("\"state\""),
            "{blob}"
        );
    }

    /// SC-004: PostgreSQL identities allocate one ordered history position under 50 concurrent
    /// writers; no process-wide lock participates because every clone checks out its own pooled
    /// connection.
    #[test]
    fn fifty_postgres_writers_allocate_contiguous_history_positions() {
        let Some(store) = crate::tests_support::postgres_store() else {
            return;
        };
        const WRITERS: usize = 50;
        const EACH: usize = 200;
        let storage = SqlStorage::new(
            store,
        );

        std::thread::scope(|scope| {
            for writer in 0..WRITERS {
                let storage = storage.clone();
                scope.spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    runtime.block_on(async move {
                        for entry in 0..EACH {
                            storage
                                .save_session_history(
                                    session(),
                                    request(&format!("{writer}:{entry}")),
                                )
                                .await
                                .unwrap();
                        }
                    });
                });
            }
        });

        let conn = storage.conn.lock().unwrap();
        let actual: Vec<i64> = conn
            .query_all("SELECT seq FROM session_history ORDER BY seq", ())
            .unwrap()
            .iter()
            .map(|row| row.get(0).unwrap())
            .collect();
        let expected: Vec<i64> = (1..=(WRITERS * EACH) as i64).collect();
        assert_eq!(actual, expected);
    }

    crate::postgres_tests!(
        seq_is_strictly_increasing_and_orders_entries_sharing_a_timestamp,
        the_replay_read_is_ordered_when_entries_share_a_timestamp,
        count_session_requests_counts_only_that_sessions_requests,
        a_client_tool_call_reads_back_with_its_outcome_and_state,
    );
}
