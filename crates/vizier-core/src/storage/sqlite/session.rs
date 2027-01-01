use anyhow::Result;
use chrono::DateTime;

use crate::storage::sql::{self, SqlValue, params};

use crate::{
    schema::{AgentId, TopicId, VizierChannelId, VizierSessionDetail},
    storage::{
        history::is_non_user_channel,
        session::{ChatTitle, ConversationRow, SessionStorage},
        sqlite::{SqlStorage, opt_text, text},
    },
};

pub(crate) fn session_detail_id(agent_id: &str, channel: &VizierChannelId, topic: &Option<TopicId>) -> String {
    format!(
        "{}#{}#{}",
        agent_id,
        channel.to_slug(),
        topic.clone().unwrap_or("DEFAULT".into())
    )
}

const COLUMNS: &str = "agent_id, channel_json, topic, title, is_thinking";

/// Insert or replace one chat's row. The channel is stored twice: as the slug history rows carry,
/// and as JSON, which a slug cannot be read back from.
pub(crate) fn write_row(
    conn: &sql::Connection<'_>,
    table: &str,
    id: &str,
    detail: &VizierSessionDetail,
) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO {table} (id, agent_id, channel, channel_json, topic, title, is_thinking) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
             ON CONFLICT (id) DO UPDATE SET agent_id = excluded.agent_id, channel = excluded.channel, \
             channel_json = excluded.channel_json, topic = excluded.topic, title = excluded.title, \
             is_thinking = excluded.is_thinking"
        ),
        params![
            id,
            detail.agent_id,
            detail.channel.to_slug(),
            serde_json::to_string(&detail.channel)?,
            detail.topic,
            detail.title,
            detail.is_thinking as i64
        ],
    )?;
    Ok(())
}

/// The chats a `SELECT {COLUMNS}` with `filter` finds. A row whose channel no longer reads is
/// left out.
fn load(conn: &sql::Connection<'_>, filter: &str, values: Vec<SqlValue>) -> Result<Vec<VizierSessionDetail>> {
    let mut out = Vec::new();
    for row in conn.query_all(&format!("SELECT {COLUMNS} FROM session_detail {filter}"), values)? {
        let channel: String = row.get(1)?;
        let Ok(channel) = serde_json::from_str::<VizierChannelId>(&channel) else {
            continue;
        };
        out.push(VizierSessionDetail {
            agent_id: row.get(0)?,
            channel,
            topic: row.get(2)?,
            title: row.get(3)?,
            is_thinking: row.get::<_, i64>(4)? != 0,
        });
    }
    Ok(out)
}

#[async_trait::async_trait]
impl SessionStorage for SqlStorage {
    async fn chat_titles(&self, agent_ids: &[String]) -> Result<Vec<ChatTitle>> {
        use std::collections::HashMap;
        if agent_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock()?;
        let places =
            (1..=agent_ids.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
        let values = || agent_ids.iter().map(|a| SqlValue::Text(a.clone())).collect::<Vec<_>>();

        let mut titles: HashMap<(String, String, String), String> = HashMap::new();
        let rows = conn.query_all(
            &format!(
                "SELECT agent_id, channel, COALESCE(topic, ''), title FROM session_detail \
                 WHERE agent_id IN ({places})"
            ),
            values(),
        )?;
        for row in &rows {
            titles.insert((row.get(0)?, row.get(1)?, row.get(2)?), row.get(3)?);
        }

        let rows = conn.query_all(
            &format!(
                "SELECT agent_id, channel, COALESCE(topic, ''), MAX(timestamp) FROM session_history \
                 WHERE agent_id IN ({places}) GROUP BY agent_id, channel, COALESCE(topic, '')"
            ),
            values(),
        )?;
        let mut out = Vec::new();
        for row in &rows {
            let (agent_id, channel, topic): (String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?);
            if is_non_user_channel(&channel) {
                continue;
            }
            let Some(last_activity) = crate::time::from_millis_opt(row.get(3)?) else {
                continue;
            };
            let title = titles.get(&(agent_id.clone(), channel.clone(), topic.clone())).cloned();
            out.push(ChatTitle { agent_id, channel, topic, title, last_activity });
        }
        Ok(out)
    }

    async fn agents_by_last_message(&self, username: &str) -> Result<Vec<String>> {
        let prefix = format!("http__{username}__");
        let conn = self.conn.lock()?;
        conn.query_all(
            &format!(
                "SELECT agent_id FROM session_history WHERE substr(channel, 1, {}) = ?1 \
                 GROUP BY agent_id ORDER BY MAX(timestamp) DESC",
                prefix.chars().count()
            ),
            params![prefix],
        )?
        .iter()
        .map(|row| Ok(row.get(0)?))
        .collect()
    }

    async fn save_session_detail(&self, session: VizierSessionDetail) -> Result<()> {
        let id = session_detail_id(&session.agent_id, &session.channel, &session.topic);
        let conn = self.conn.lock()?;
        write_row(&conn, "session_detail", &id, &session)
    }

    async fn update_session_detail(&self, session: VizierSessionDetail) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE session_detail SET title = ?1, is_thinking = ?2 \
             WHERE agent_id = ?3 AND channel = ?4 AND topic = ?5",
            params![
                session.title,
                session.is_thinking as i64,
                session.agent_id,
                session.channel.to_slug(),
                session.topic
            ],
        )?;
        Ok(())
    }

    async fn conversation_rows(
        &self,
        agent_id: &str,
        q: Option<&str>,
    ) -> Result<Vec<ConversationRow>> {
        use std::collections::{BTreeMap, HashMap, HashSet};
        let conn = self.conn.lock()?;

        // Every (channel, topic) with when it began and last moved.
        let mut stmt = conn.prepare(
            "SELECT channel, COALESCE(topic, ''), MIN(timestamp), MAX(timestamp) FROM session_history \
             WHERE agent_id = ?1 GROUP BY channel, topic",
        )?;
        let spans = stmt
            .query_map(params![agent_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .collect::<sql::Result<Vec<_>>>()?;

        let mut titles: HashMap<(String, String), String> = HashMap::new();
        for row in conn.query_all(
            "SELECT channel, COALESCE(topic, ''), title FROM session_detail WHERE agent_id = ?1",
            params![agent_id],
        )? {
            titles.insert((row.get(0)?, row.get(1)?), row.get(2)?);
        }

        let needle = q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
        // Where the text was found, as (channel, topic) pairs: in what was said, not in tool output.
        let mut by_message: HashSet<(String, String)> = HashSet::new();
        if let Some(needle) = &needle {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT channel, COALESCE(topic, '') FROM session_history \
                 WHERE agent_id = ?1 AND lower(text) LIKE ?2 ESCAPE '\\'",
            )?;
            let like = format!(
                "%{}%",
                needle
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            );
            by_message.extend(
                stmt.query_map(params![agent_id, like], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .flatten(),
            );
        }
        let title_has = |channel: &str, topic: &str| {
            needle.as_ref().is_some_and(|n| {
                titles
                    .get(&(channel.to_string(), topic.to_string()))
                    .is_some_and(|t| t.to_lowercase().contains(n))
            })
        };

        // Per channel: topics by when they began.
        let mut channels: BTreeMap<String, Vec<(i64, i64, String)>> = BTreeMap::new();
        for (channel, topic, first, last) in spans {
            // A removed Workspace's or project's leftovers are no one's chats; consultations are
            // listed, and the service shows them only to the consulted agent's editors.
            if is_non_user_channel(&channel)
                || channel.starts_with("project__")
                || channel.starts_with("workspace__")
            {
                continue;
            }
            channels
                .entry(channel)
                .or_default()
                .push((first, last, topic));
        }

        let mut rows: Vec<ConversationRow> = vec![];
        for (channel, mut topics) in channels {
            topics.sort();
            let count = topics.len() as u64;
            if channel.starts_with("http__") || channel.starts_with("app__") {
                // A WebUI or app conversation is a topic: each is its own row.
                for (i, (_, last, topic)) in topics.iter().enumerate() {
                    if needle.is_some()
                        && !title_has(&channel, topic)
                        && !by_message.contains(&(channel.clone(), topic.clone()))
                    {
                        continue;
                    }
                    let Some(last_activity) = crate::time::from_millis_opt(*last) else {
                        continue;
                    };
                    rows.push(ConversationRow {
                        title: titles.get(&(channel.clone(), topic.clone())).cloned(),
                        channel: channel.clone(),
                        topics: count,
                        last_activity,
                        latest_topic: topic.clone(),
                        latest_ordinal: i as u64 + 1,
                    });
                }
            } else {
                // Anywhere else the channel is the conversation.
                let Some(latest) = topics.iter().max_by_key(|t| (t.1, t.0)).cloned() else {
                    continue;
                };
                let matched = needle.is_none()
                    || topics.iter().any(|t| {
                        title_has(&channel, &t.2)
                            || by_message.contains(&(channel.clone(), t.2.clone()))
                    });
                if !matched {
                    continue;
                }
                let Some(last_activity) = crate::time::from_millis_opt(latest.1) else {
                    continue;
                };
                let ordinal = topics.iter().position(|t| t.2 == latest.2).unwrap_or(0) as u64 + 1;
                rows.push(ConversationRow {
                    title: titles.get(&(channel.clone(), latest.2.clone())).cloned(),
                    channel,
                    topics: count,
                    last_activity,
                    latest_topic: latest.2,
                    latest_ordinal: ordinal,
                });
            }
        }
        rows.sort_by(|a, b| {
            b.last_activity
                .cmp(&a.last_activity)
                .then_with(|| b.key().cmp(&a.key()))
        });
        Ok(rows)
    }

    async fn thinking_agents(&self) -> Result<std::collections::HashSet<String>> {
        let conn = self.conn.lock()?;
        let mut ids = std::collections::HashSet::new();
        for row in conn.query_all("SELECT DISTINCT agent_id FROM session_detail WHERE is_thinking <> 0", ())? {
            ids.insert(row.get(0)?);
        }
        Ok(ids)
    }

    async fn reset_thinking_except(
        &self,
        agent_id: &str,
        keep: &[crate::schema::VizierSession],
    ) -> Result<usize> {
        let conn = self.conn.lock()?;
        let kept: std::collections::HashSet<(String, String)> = keep
            .iter()
            .filter(|s| s.0 == agent_id)
            .map(|s| (s.1.to_slug(), s.2.clone().unwrap_or_default()))
            .collect();
        let thinking = conn.query_all(
            "SELECT id, channel, COALESCE(topic, '') FROM session_detail \
             WHERE agent_id = ?1 AND is_thinking <> 0",
            params![agent_id],
        )?;
        let mut reset = 0;
        for row in thinking {
            if kept.contains(&(row.get(1)?, row.get(2)?)) {
                continue;
            }
            let id: String = row.get(0)?;
            conn.execute("UPDATE session_detail SET is_thinking = 0 WHERE id = ?1", params![id])?;
            reset += 1;
        }
        Ok(reset)
    }

    async fn update_thinking_state(
        &self,
        agent_id: AgentId,
        channel: VizierChannelId,
        topic: Option<TopicId>,
        is_thinking: bool,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "UPDATE session_detail SET is_thinking = ?1 WHERE agent_id = ?2 AND channel = ?3 AND topic = ?4",
            params![is_thinking as i64, agent_id, channel.to_slug(), topic],
        )?;
        Ok(())
    }

    async fn get_session_detail_by_topic(
        &self,
        agent_id: AgentId,
        channel: VizierChannelId,
        topic: Option<TopicId>,
    ) -> Result<Option<VizierSessionDetail>> {
        let conn = self.conn.lock()?;
        let found = load(
            &conn,
            "WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
            vec![text(agent_id), text(channel.to_slug()), opt_text(topic)],
        )?;
        Ok(found.into_iter().next())
    }

    async fn get_session_list(
        &self,
        agent_id: AgentId,
        channel: Option<VizierChannelId>,
    ) -> Result<Vec<VizierSessionDetail>> {
        let conn = self.conn.lock()?;
        match channel {
            Some(channel) => load(
                &conn,
                "WHERE agent_id = ?1 AND channel = ?2",
                vec![text(agent_id), text(channel.to_slug())],
            ),
            None => load(&conn, "WHERE agent_id = ?1", vec![text(agent_id)]),
        }
    }

    async fn delete_session(
        &self,
        agent_id: AgentId,
        channel: VizierChannelId,
        topic: TopicId,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "DELETE FROM session_detail WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
            params![agent_id, channel.to_slug(), topic],
        )?;

        // Its detached scripts go with it. Their tasks are stopped by
        // `DetachedScripts::delete_session` before this runs.
        let session_channel = serde_json::to_string(&channel)?;
        conn.execute(
            "DELETE FROM detached_script WHERE agent_id = ?1 AND session_channel = ?2              AND session_topic IS NOT DISTINCT FROM ?3",
            params![agent_id, session_channel, topic],
        )?;

        // Its notifications go with it (their read rows cascade), so the inbox never shows a
        // row about a conversation that no longer exists. The session is stored as JSON, and
        // serialization of it is deterministic.
        let source = serde_json::to_string(&crate::schema::VizierSession(
            agent_id.clone(),
            channel.clone(),
            Some(topic.clone()),
        ))?;
        conn.execute("DELETE FROM notification WHERE source_session = ?1", params![source])?;

        // The topic's client tool calls, and the state its pages saved, go with it.
        conn.execute(
            "DELETE FROM client_tool_call WHERE agent_id = ?1 AND channel = ?2 \
             AND topic IS NOT DISTINCT FROM ?3",
            params![agent_id, channel.to_slug(), topic],
        )?;
        // Its interactive pages and their versions. Their HTML blobs are removed by
        // `UiPages::delete_session_blobs`, which the conversation's deletion calls first.
        super::ui_page::delete_session_pages(
            &conn,
            &crate::schema::VizierSession(agent_id.clone(), channel.clone(), Some(topic.clone())),
        )?;
        // The questions it asked, and the values it asked for.
        super::question::delete_session(&conn, &agent_id, &channel.to_slug(), &topic)?;
        // So do its scratch files.
        conn.execute(
            "DELETE FROM scratch_file WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
            params![agent_id, channel.to_slug(), topic],
        )?;
        // And its pending turns.
        conn.execute(
            "DELETE FROM session_turn WHERE agent_id = ?1 AND channel = ?2 AND topic = COALESCE(?3, '')",
            params![agent_id, channel.to_slug(), topic],
        )?;

        // How far it was reflected on. What was learned from it stays.
        super::learning::delete_progress(&conn, &agent_id, &channel.to_slug(), &topic)?;

        // Its messages go with it: the history rows, and the reactions and platform links
        // keyed by their uid. Deleted explicitly, like the pieces above, since the cascades
        // only fire with `PRAGMA foreign_keys` on. A topic-less session is stored as NULL.
        let history_of_session = "SELECT uid FROM session_history WHERE agent_id = ?1 AND channel = ?2 \
             AND (topic = ?3 OR (?3 = '' AND topic IS NULL))";
        conn.execute(
            &format!("DELETE FROM message_reaction WHERE history_uid IN ({history_of_session})"),
            params![agent_id, channel.to_slug(), topic],
        )?;
        conn.execute(
            &format!(
                "DELETE FROM platform_message_link WHERE history_uid IN ({history_of_session})"
            ),
            params![agent_id, channel.to_slug(), topic],
        )?;
        conn.execute(
            "DELETE FROM session_history WHERE agent_id = ?1 AND channel = ?2 \
             AND (topic = ?3 OR (?3 = '' AND topic IS NULL))",
            params![agent_id, channel.to_slug(), topic],
        )?;

        // Its transient session-file records and message artifact references go with it; the
        // upload blobs are removed by `SessionFiles` after this commit.
        let session_slug = format!("{}__{}__{}", agent_id, channel.to_slug(), topic);
        conn.execute(
            "DELETE FROM session_file WHERE agent_id = ?1 AND session_slug = ?2",
            params![agent_id, session_slug],
        )?;
        conn.execute(
            "DELETE FROM artifact_reference WHERE kind = 'message' AND agent_id = ?1 AND session_slug = ?2",
            params![agent_id, session_slug],
        )?;
        Ok(())
    }

    async fn find_sessions_by_topic(
        &self,
        agent_id: &str,
        topic: &str,
    ) -> Result<Vec<VizierSessionDetail>> {
        let conn = self.conn.lock()?;
        load(&conn, "WHERE agent_id = ?1 AND topic = ?2", vec![text(agent_id), text(topic)])
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::sql::SqlStore;
    use rusqlite::Connection;

    use super::*;

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::tests_support::test_store(|| {
            let conn = Connection::open_in_memory().unwrap();
            crate::storage::sqlite::init_artifact_schema(&conn).unwrap();
            crate::storage::sqlite::init_history_schema(&conn).unwrap();
            conn.execute_batch(
                "CREATE TABLE session_detail (id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, channel TEXT NOT NULL, \
                 channel_json TEXT NOT NULL, topic TEXT, title TEXT NOT NULL, is_thinking INTEGER NOT NULL);",
            )
            .unwrap();
            SqlStore::sqlite(conn)
        });
        let storage = SqlStorage::new(
            store,
        );
        (storage, dir)
    }

    fn say(
        s: &SqlStorage,
        n: &mut i64,
        agent: &str,
        channel: &str,
        topic: Option<&str>,
        ts: i64,
        text: &str,
    ) {
        *n += 1;
        let conn = s.conn.lock().unwrap();
        conn.execute(
            &format!(
                "INSERT INTO session_history (uid, agent_id, channel, topic, timestamp, content_type, data, seq, author, text) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 'Request', ?6, {}, 'person', ?7)",
                conn.dialect().next_sequence_value("session_history", "seq")
            ),
            params![n.to_string(), agent, channel, topic, ts, serde_json::json!({ "text": text }).to_string(), text],
        )
        .unwrap();
    }

    fn title(s: &SqlStorage, agent: &str, channel: VizierChannelId, topic: &str, title: &str) {
        let detail = VizierSessionDetail {
            agent_id: agent.into(),
            channel: channel.clone(),
            topic: Some(topic.into()),
            title: title.into(),
            is_thinking: false,
        };
        let id = format!("{agent}#{}#{topic}", channel.to_slug());
        write_row(&s.conn.lock().unwrap(), "session_detail", &id, &detail).unwrap();
    }

    #[tokio::test]
    async fn deleting_a_session_deletes_its_messages_and_nothing_else() {
        let store = crate::tests_support::test_store(|| {
            let conn = Connection::open_in_memory().unwrap();
            SqlStorage::init_schema(&conn).unwrap();
            SqlStore::sqlite(conn)
        });
        let s = SqlStorage::new(
            store,
        );
        let mut n = 0;
        let web = "http__ana__vizier-webui";
        let channel = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
        say(&s, &mut n, "a", web, Some("t1"), 1, "doomed");
        say(&s, &mut n, "a", web, Some("t2"), 2, "kept topic");
        say(&s, &mut n, "a", "discord__1", None, 3, "kept channel");
        title(&s, "a", channel.clone(), "t1", "doomed");
        {
            let conn = s.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO message_reaction (history_uid, reactor_id, emoji, added_at) VALUES ('1', 'u', 'x', 0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO platform_message_link (agent_id, platform, chat_id, message_id, history_uid) \
                 VALUES ('a', 'discord', 'c', 'm', '1')",
                [],
            )
            .unwrap();
        }

        s.delete_session("a".into(), channel, "t1".into())
            .await
            .unwrap();

        let count = |sql: &str| -> i64 {
            s.conn
                .lock()
                .unwrap()
                .query_row(sql, [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            count("SELECT COUNT(*) FROM session_history WHERE topic = 't1'"),
            0
        );
        assert_eq!(count("SELECT COUNT(*) FROM session_history"), 2);
        assert_eq!(count("SELECT COUNT(*) FROM message_reaction"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM platform_message_link"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM session_detail"), 0);
    }

    #[tokio::test]
    async fn learning_deleting_a_session_keeps_what_was_learned_from_it() {
        use crate::schema::{VizierSession, learning::LearningEntry};
        use crate::storage::learning::{Finished, LearningStorage};

        let s = SqlStorage::new(crate::tests_support::test_store(|| {
            let conn = Connection::open_in_memory().unwrap();
            SqlStorage::init_schema(&conn).unwrap();
            SqlStore::sqlite(conn)
        }));
        let channel = VizierChannelId::HTTP("ana".into(), "vizier-webui".into());
        let chat = VizierSession("a".into(), channel.clone(), Some("t1".into()));
        let kept = VizierSession("a".into(), channel.clone(), Some("t2".into()));
        let now = crate::time::from_millis(1_800_000_000_000);
        s.learning_make_due(&chat, now).await.unwrap();
        s.learning_make_due(&kept, now).await.unwrap();
        let entry = LearningEntry {
            id: "r1".into(),
            agent_id: "a".into(),
            session: chat.clone(),
            learned: vec!["Ana works in Jakarta.".into()],
            noticed: vec![],
            created_at: now,
            reviewed_by: None,
            reviewed_at: None,
        };
        let finished = Finished { reflected_seq: 1, entry: Some(entry.clone()), more_left: true };
        s.learning_finish(&chat, finished, now).await.unwrap();

        s.delete_session("a".into(), channel, "t1".into())
            .await
            .unwrap();

        assert_eq!(s.learning_progress(&chat).await.unwrap(), None);
        assert!(s.learning_progress(&kept).await.unwrap().is_some());
        assert_eq!(s.learning_entry("a", "r1").await.unwrap(), Some(entry));
    }

    #[tokio::test]
    async fn conversations_are_channels_newest_first_without_the_ones_nobody_talks_on() {
        let (s, _d) = setup();
        let mut n = 0;
        let web = "http__ana__vizier-webui";
        say(&s, &mut n, "a", "discord__1", None, 100, "hello");
        say(&s, &mut n, "a", web, Some("t1"), 50, "first");
        say(&s, &mut n, "a", web, Some("t2"), 300, "second");
        say(&s, &mut n, "a", web, Some("t1"), 200, "again");
        let app = "app__ana__ap_1";
        say(&s, &mut n, "a", app, Some("main"), 40, "build it");
        say(&s, &mut n, "a", app, Some("sched-digest"), 30, "asked");
        say(&s, &mut n, "a", "task__digest__1", None, 999, "scheduled");
        say(
            &s,
            &mut n,
            "a",
            "DREAM__x__extraction",
            None,
            999,
            "dreaming",
        );
        say(&s, &mut n, "b", "telegram__9", None, 999, "someone else's");
        title(
            &s,
            "a",
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            "t2",
            "vector-db-review",
        );

        let rows = s.conversation_rows("a", None).await.unwrap();
        let shown: Vec<(&str, u64, &str, u64)> = rows
            .iter()
            .map(|r| {
                (
                    r.channel.as_str(),
                    r.topics,
                    r.latest_topic.as_str(),
                    r.latest_ordinal,
                )
            })
            .collect();
        // A WebUI topic is a row of its own (topic 2 moved last, then Discord, then topic 1 at
        // 200), and so is each of an app's conversations.
        assert_eq!(
            shown,
            vec![
                (web, 2, "t2", 2),
                (web, 2, "t1", 1),
                ("discord__1", 1, "", 1),
                (app, 2, "main", 2),
                (app, 2, "sched-digest", 1),
            ]
        );
        assert_eq!(rows[0].title.as_deref(), Some("vector-db-review"));
        assert_eq!(rows[1].title, None);
    }

    #[tokio::test]
    async fn q_finds_a_title_or_a_message_and_treats_wildcards_as_text() {
        let (s, _d) = setup();
        let mut n = 0;
        say(
            &s,
            &mut n,
            "a",
            "discord__1",
            None,
            100,
            "the quarterly budget",
        );
        say(&s, &mut n, "a", "discord__2", None, 200, "50% off");
        say(
            &s,
            &mut n,
            "a",
            "http__ana__vizier-webui",
            Some("t1"),
            300,
            "hi",
        );
        title(
            &s,
            "a",
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            "t1",
            "Budget planning",
        );

        let ids =
            |rows: Vec<ConversationRow>| rows.into_iter().map(|r| r.channel).collect::<Vec<_>>();
        assert_eq!(
            ids(s.conversation_rows("a", Some("BUDGET")).await.unwrap()),
            vec!["http__ana__vizier-webui", "discord__1"]
        );
        // Only the topic that has the word, not its sibling.
        say(
            &s,
            &mut n,
            "a",
            "http__ana__vizier-webui",
            Some("t2"),
            400,
            "unrelated",
        );
        let both = s.conversation_rows("a", Some("budget")).await.unwrap();
        assert_eq!(
            both.iter()
                .filter(|r| r.channel.starts_with("http__"))
                .count(),
            1
        );
        assert_eq!(
            ids(s.conversation_rows("a", Some("50%")).await.unwrap()),
            vec!["discord__2"]
        );
        assert_eq!(
            ids(s.conversation_rows("a", Some("%")).await.unwrap()),
            vec!["discord__2"]
        );
        assert!(
            s.conversation_rows("a", Some("nothing like this"))
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// A removed project's chat is a `project__` channel and never appears in the regular
    /// Sessions list, search or picker.
    #[tokio::test]
    async fn project_chats_stay_out_of_the_regular_list_and_search() {
        let (s, _d) = setup();
        let mut n = 0;
        say(
            &s,
            &mut n,
            "a",
            "project__ana__p3xY9aQ2mZ",
            Some("t1"),
            100,
            "rename the parser",
        );
        say(
            &s,
            &mut n,
            "a",
            "http__ana__vizier-webui",
            Some("t0"),
            50,
            "hello",
        );
        title(
            &s,
            "a",
            VizierChannelId::Project("ana".into(), "p3xY9aQ2mZ".into()),
            "t1",
            "parser work",
        );
        let rows = s.conversation_rows("a", None).await.unwrap();
        assert!(
            rows.iter().all(|r| !r.channel.starts_with("project__")),
            "{rows:?}"
        );
        // Neither its title nor its message text surfaces through search.
        assert!(
            s.conversation_rows("a", Some("parser work"))
                .await
                .unwrap()
                .iter()
                .all(|r| !r.channel.starts_with("project__"))
        );
        assert!(
            s.conversation_rows("a", Some("rename the parser"))
                .await
                .unwrap()
                .iter()
                .all(|r| !r.channel.starts_with("project__"))
        );
    }

    crate::postgres_tests!(
        deleting_a_session_deletes_its_messages_and_nothing_else,
        conversations_are_channels_newest_first_without_the_ones_nobody_talks_on,
        q_finds_a_title_or_a_message_and_treats_wildcards_as_text,
        project_chats_stay_out_of_the_regular_list_and_search,
    );
}
