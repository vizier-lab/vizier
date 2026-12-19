//! The one implementation of [`LearningStorage`], over SQLite and PostgreSQL.

use anyhow::Result;

use crate::{
    learning::{Failure, MAX_ATTEMPTS, RATE_LIMIT_DELAY, RETRY_DELAYS},
    schema::{
        VizierSession,
        learning::{ChangeAction, ChangeKind, LearningChange, LearningEntry, LearningProgress},
    },
    storage::{
        fence::Scope,
        learning::{Finished, LearningStorage},
        sql::{self, Connection, Row, params},
        sqlite::{SqlStorage, fence::check_fence},
    },
    time::{Timestamp, from_millis},
};

/// The key of a chat's progress row.
fn key(session: &VizierSession) -> (&str, String, &str) {
    (
        &session.0,
        session.1.to_slug(),
        session.2.as_deref().unwrap_or(""),
    )
}

/// The chat is due at `at`. Called inside the transaction that gave the reason.
pub(crate) fn make_due(conn: &Connection, session: &VizierSession, at: Timestamp) -> Result<()> {
    let (agent_id, channel, topic) = key(session);
    conn.execute(
        "INSERT INTO learning_progress (agent_id, channel, topic, session, due_at) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT (agent_id, channel, topic) DO UPDATE SET due_at = ?5, attempts = 0",
        params![
            agent_id,
            channel,
            topic,
            serde_json::to_string(session)?,
            at.timestamp_millis()
        ],
    )?;
    Ok(())
}

/// Forget how far a chat was read. Its entries stay.
pub(crate) fn delete_progress(
    conn: &Connection,
    agent_id: &str,
    channel: &str,
    topic: &str,
) -> sql::Result<usize> {
    conn.execute(
        "DELETE FROM learning_progress WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
        params![agent_id, channel, topic],
    )
}

/// Record one change of a reflection, on the connection already held: the transaction that makes
/// the change, where there is one. Recording the same change twice keeps one row.
pub(crate) fn record_change(
    conn: &Connection,
    agent_id: &str,
    reflection_id: &str,
    change: &LearningChange,
) -> Result<()> {
    conn.execute(
        "INSERT INTO learning_change (reflection_id, agent_id, kind, action, bundle, name, seq, at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT DO NOTHING",
        params![
            reflection_id,
            agent_id,
            change.kind.as_str(),
            change.action.as_str(),
            change.bundle,
            change.name,
            change.seq,
            crate::time::now().timestamp_millis()
        ],
    )?;
    Ok(())
}

const PROGRESS: &str =
    "SELECT session, reflected_seq, due_at, running, reflection_id, attempts FROM learning_progress";

/// `None` for a row whose chat no longer parses: skipped, not fatal.
fn progress(row: &Row) -> sql::Result<Option<LearningProgress>> {
    let session: String = row.get(0)?;
    let Ok(session) = serde_json::from_str(&session) else {
        tracing::warn!("skipping an unreadable learning progress row");
        return Ok(None);
    };
    Ok(Some(LearningProgress {
        session,
        reflected_seq: row.get(1)?,
        due_at: row.get::<_, Option<i64>>(2)?.map(from_millis),
        running: row.get::<_, i64>(3)? != 0,
        reflection_id: row.get(4)?,
        attempts: row.get::<_, i64>(5)? as u32,
    }))
}

fn read_progress(conn: &Connection, session: &VizierSession) -> Result<Option<LearningProgress>> {
    let (agent_id, channel, topic) = key(session);
    let rows = conn.query_all(
        &format!("{PROGRESS} WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3"),
        params![agent_id, channel, topic],
    )?;
    Ok(match rows.first() {
        Some(row) => progress(row)?,
        None => None,
    })
}

const ENTRY: &str = "SELECT id, agent_id, session, learned, noticed, created_at, reviewed_by, \
                     reviewed_at FROM learning_entry";

fn entries(rows: Vec<Row>) -> Result<Vec<LearningEntry>> {
    let mut out = vec![];
    for row in rows {
        let session: String = row.get(2)?;
        let Ok(session) = serde_json::from_str(&session) else {
            tracing::warn!("skipping an unreadable learning entry");
            continue;
        };
        let learned: String = row.get(3)?;
        let noticed: String = row.get(4)?;
        out.push(LearningEntry {
            id: row.get(0)?,
            agent_id: row.get(1)?,
            session,
            learned: serde_json::from_str(&learned)?,
            noticed: serde_json::from_str(&noticed)?,
            created_at: from_millis(row.get(5)?),
            reviewed_by: row.get(6)?,
            reviewed_at: row.get::<_, Option<i64>>(7)?.map(from_millis),
        });
    }
    Ok(out)
}

impl SqlStorage {
    /// Run `write` in one transaction, after checking this process still owns `scope`.
    fn learning_fenced<T>(
        &self,
        scope: Scope,
        write: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        check_fence(&tx, &self.fences, &scope)?;
        let out = write(&tx)?;
        tx.commit()?;
        Ok(out)
    }
}

/// The scope of a chat's progress: its agent's.
fn agent(agent_id: &str) -> Scope {
    Scope::Agent(agent_id.to_owned())
}

/// Due again with no failure counted. A due time a turn set meanwhile is kept.
const RELEASE: &str = "UPDATE learning_progress SET running = 0, due_at = COALESCE(due_at, ?2), \
                       owner_node = NULL, owner_token = NULL";

#[async_trait::async_trait]
impl LearningStorage for SqlStorage {
    async fn learning_reviewed_counts(
        &self,
        agent_id: &str,
    ) -> Result<std::collections::HashMap<String, usize>> {
        let rows = self.conn.lock()?.query_all(
            "SELECT reviewed_by, COUNT(*) FROM learning_entry \
             WHERE agent_id = ?1 AND reviewed_by IS NOT NULL GROUP BY reviewed_by",
            params![agent_id],
        )?;
        rows.iter()
            .map(|row| Ok((row.get(0)?, row.get::<_, i64>(1)? as usize)))
            .collect()
    }

    async fn learning_chats_since(
        &self,
        agent_id: &str,
        since: Timestamp,
    ) -> Result<Vec<VizierSession>> {
        let rows = self.conn.lock()?.query_all(
            "SELECT MAX(data) FROM session_history \
             WHERE agent_id = ?1 AND timestamp > ?2 \
             AND content_type IN ('Response', 'AssistantMessage') \
             GROUP BY channel, topic",
            params![agent_id, since.timestamp_millis()],
        )?;
        let mut chats = vec![];
        for row in &rows {
            let data: String = row.get(0)?;
            if let Ok(entry) = serde_json::from_str::<crate::schema::SessionHistory>(&data) {
                chats.push(entry.vizier_session);
            }
        }
        Ok(chats)
    }

    async fn learning_progress(
        &self,
        session: &VizierSession,
    ) -> Result<Option<LearningProgress>> {
        read_progress(&self.conn.lock()?, session)
    }

    async fn learning_next_due(
        &self,
        agent_id: &str,
        after: Timestamp,
    ) -> Result<Option<Timestamp>> {
        let next: Option<i64> = self.conn.lock()?.query_row(
            "SELECT MIN(due_at) FROM learning_progress \
             WHERE agent_id = ?1 AND due_at > ?2 AND running = 0",
            params![agent_id, after.timestamp_millis()],
            |row| row.get(0),
        )?;
        Ok(next.map(from_millis))
    }

    async fn learning_due(&self, agent_id: &str, now: Timestamp) -> Result<Vec<LearningProgress>> {
        let rows = self.conn.lock()?.query_all(
            &format!(
                "{PROGRESS} WHERE agent_id = ?1 AND due_at IS NOT NULL AND due_at <= ?2 \
                 AND running = 0 ORDER BY due_at, channel, topic"
            ),
            params![agent_id, now.timestamp_millis()],
        )?;
        let mut out = vec![];
        for row in &rows {
            out.extend(progress(row)?);
        }
        Ok(out)
    }

    async fn learning_make_due(&self, session: &VizierSession, at: Timestamp) -> Result<()> {
        self.learning_fenced(agent(&session.0), |tx| make_due(tx, session, at))
    }

    async fn learning_claim(
        &self,
        session: &VizierSession,
        now: Timestamp,
    ) -> Result<Option<LearningProgress>> {
        let (owner_node, owner_token) = self.fences.owner_of(&agent(&session.0));
        let (agent_id, channel, topic) = key(session);
        self.learning_fenced(agent(&session.0), |tx| {
            let taken = tx.execute(
                "UPDATE learning_progress SET running = 1, due_at = NULL, \
                 reflection_id = COALESCE(reflection_id, ?4), owner_node = ?5, owner_token = ?6 \
                 WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3 AND running = 0 \
                 AND due_at IS NOT NULL AND due_at <= ?7",
                params![
                    agent_id,
                    channel,
                    topic,
                    uuid::Uuid::new_v4().to_string(),
                    owner_node,
                    owner_token,
                    now.timestamp_millis()
                ],
            )?;
            if taken == 0 {
                return Ok(None);
            }
            read_progress(tx, session)
        })
    }

    async fn learning_finish(
        &self,
        session: &VizierSession,
        finished: Finished,
        now: Timestamp,
    ) -> Result<()> {
        let (agent_id, channel, topic) = key(session);
        self.learning_fenced(agent(&session.0), |tx| {
            if let Some(entry) = &finished.entry {
                tx.execute(
                    "INSERT INTO learning_entry \
                     (id, agent_id, session, learned, noticed, created_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (id) DO NOTHING",
                    params![
                        entry.id,
                        entry.agent_id,
                        serde_json::to_string(&entry.session)?,
                        serde_json::to_string(&entry.learned)?,
                        serde_json::to_string(&entry.noticed)?,
                        entry.created_at.timestamp_millis()
                    ],
                )?;
            }
            let more = finished.more_left.then(|| now.timestamp_millis());
            tx.execute(
                "UPDATE learning_progress SET reflected_seq = ?4, running = 0, \
                 reflection_id = NULL, attempts = 0, \
                 due_at = COALESCE(due_at, CAST(?5 AS BIGINT)), \
                 owner_node = NULL, owner_token = NULL \
                 WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
                params![agent_id, channel, topic, finished.reflected_seq, more],
            )?;
            Ok(())
        })
    }

    async fn learning_fail(
        &self,
        session: &VizierSession,
        failure: Failure,
        now: Timestamp,
    ) -> Result<()> {
        let (agent_id, channel, topic) = key(session);
        let after = |delay: std::time::Duration| now.timestamp_millis() + delay.as_millis() as i64;
        self.learning_fenced(agent(&session.0), |tx| {
            match failure {
                Failure::RateLimited => tx.execute(
                    "UPDATE learning_progress SET running = 0, \
                     due_at = COALESCE(due_at, ?4), owner_node = NULL, owner_token = NULL \
                     WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
                    params![agent_id, channel, topic, after(RATE_LIMIT_DELAY)],
                )?,
                // One statement, so a turn ending at the same moment is never overwritten: a due
                // time it set stays, and its chat keeps its zero failures.
                Failure::Error => tx.execute(
                    "UPDATE learning_progress SET running = 0, \
                     attempts = CASE WHEN due_at IS NULL THEN attempts + 1 ELSE attempts END, \
                     due_at = COALESCE(due_at, CASE \
                         WHEN attempts + 1 >= ?6 THEN NULL \
                         WHEN attempts + 1 = 2 THEN CAST(?5 AS BIGINT) \
                         ELSE CAST(?4 AS BIGINT) END), \
                     owner_node = NULL, owner_token = NULL \
                     WHERE agent_id = ?1 AND channel = ?2 AND topic = ?3",
                    params![
                        agent_id,
                        channel,
                        topic,
                        after(RETRY_DELAYS[0]),
                        after(RETRY_DELAYS[1]),
                        i64::from(MAX_ATTEMPTS)
                    ],
                )?,
            };
            Ok(())
        })
    }

    async fn learning_release(&self, session: &VizierSession, now: Timestamp) -> Result<()> {
        let (agent_id, channel, topic) = key(session);
        self.learning_fenced(agent(&session.0), |tx| {
            tx.execute(
                &format!("{RELEASE} WHERE agent_id = ?1 AND channel = ?3 AND topic = ?4"),
                params![agent_id, now.timestamp_millis(), channel, topic],
            )?;
            Ok(())
        })
    }

    async fn learning_release_running(&self, agent_id: &str, now: Timestamp) -> Result<usize> {
        self.learning_fenced(agent(agent_id), |tx| {
            Ok(tx.execute(
                &format!("{RELEASE} WHERE agent_id = ?1 AND running = 1"),
                params![agent_id, now.timestamp_millis()],
            )?)
        })
    }

    async fn learning_record_change(
        &self,
        agent_id: &str,
        reflection_id: &str,
        change: &LearningChange,
    ) -> Result<()> {
        record_change(&self.conn.lock()?, agent_id, reflection_id, change)
    }

    async fn learning_changes(
        &self,
        agent_id: &str,
        reflection_id: &str,
    ) -> Result<Vec<LearningChange>> {
        let rows = self.conn.lock()?.query_all(
            "SELECT kind, action, bundle, name, seq FROM learning_change \
             WHERE agent_id = ?1 AND reflection_id = ?2 ORDER BY at, kind, bundle, name, seq",
            params![agent_id, reflection_id],
        )?;
        let mut out = vec![];
        for row in rows {
            let kind: String = row.get(0)?;
            let action: String = row.get(1)?;
            let (Some(kind), Some(action)) = (ChangeKind::parse(&kind), ChangeAction::parse(&action))
            else {
                continue;
            };
            out.push(LearningChange {
                kind,
                action,
                bundle: row.get(2)?,
                name: row.get(3)?,
                seq: row.get(4)?,
            });
        }
        Ok(out)
    }

    async fn learning_entries(
        &self,
        agent_id: &str,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<LearningEntry>> {
        entries(self.conn.lock()?.query_all(
            &format!(
                "{ENTRY} WHERE agent_id = ?1 AND created_at < ?2 \
                 ORDER BY created_at DESC, id DESC LIMIT ?3"
            ),
            params![
                agent_id,
                before.map_or(i64::MAX, |at| at.timestamp_millis()),
                limit as i64
            ],
        )?)
    }

    async fn learning_entry(&self, agent_id: &str, id: &str) -> Result<Option<LearningEntry>> {
        let found = entries(self.conn.lock()?.query_all(
            &format!("{ENTRY} WHERE agent_id = ?1 AND id = ?2"),
            params![agent_id, id],
        )?)?;
        Ok(found.into_iter().next())
    }

    async fn learning_unreviewed(
        &self,
        agent_id: &str,
        before: Timestamp,
    ) -> Result<Vec<LearningEntry>> {
        entries(self.conn.lock()?.query_all(
            &format!(
                "{ENTRY} WHERE agent_id = ?1 AND reviewed_by IS NULL AND created_at < ?2 \
                 ORDER BY created_at, id"
            ),
            params![agent_id, before.timestamp_millis()],
        )?)
    }

    async fn learning_unreviewed_count(&self, agent_id: &str) -> Result<usize> {
        let count: i64 = self.conn.lock()?.query_row(
            "SELECT COUNT(*) FROM learning_entry WHERE agent_id = ?1 AND reviewed_by IS NULL",
            [agent_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    async fn learning_import_entries(&self, entries: &[LearningEntry]) -> Result<usize> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        for entry in entries {
            tx.execute(
                "INSERT INTO learning_entry \
                 (id, agent_id, session, learned, noticed, created_at, reviewed_by, reviewed_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    entry.id,
                    entry.agent_id,
                    serde_json::to_string(&entry.session)?,
                    serde_json::to_string(&entry.learned)?,
                    serde_json::to_string(&entry.noticed)?,
                    entry.created_at.timestamp_millis(),
                    entry.reviewed_by,
                    entry.reviewed_at.map(|t| t.timestamp_millis())
                ],
            )?;
        }
        tx.commit()?;
        Ok(entries.len())
    }

    async fn learning_mark_reviewed(
        &self,
        agent_id: &str,
        ids: &[String],
        cycle_id: &str,
        at: Timestamp,
    ) -> Result<()> {
        self.learning_fenced(Scope::Control, |tx| {
            for id in ids {
                tx.execute(
                    "UPDATE learning_entry SET reviewed_by = ?3, reviewed_at = ?4 \
                     WHERE agent_id = ?1 AND id = ?2 AND reviewed_by IS NULL",
                    params![agent_id, id, cycle_id, at.timestamp_millis()],
                )?;
            }
            Ok(())
        })
    }

    async fn learning_versions(
        &self,
        agent_id: &str,
        kind: ChangeKind,
        bundle: &str,
        name: &str,
    ) -> Result<Vec<(i64, String)>> {
        let rows = self.conn.lock()?.query_all(
            "SELECT c.seq, e.id FROM learning_change c \
             JOIN learning_entry e ON e.id = c.reflection_id AND e.agent_id = c.agent_id \
             WHERE c.agent_id = ?1 AND c.kind = ?2 AND c.bundle = ?3 AND c.name = ?4 \
             ORDER BY c.seq",
            params![agent_id, kind.as_str(), bundle, name],
        )?;
        let mut out = vec![];
        for row in rows {
            out.push((row.get(0)?, row.get(1)?));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::schema::VizierChannelId;
    use crate::storage::sql::SqlStore;
    use crate::tests_support::{node_storage, test_store};

    fn sqlite() -> SqlStore {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        SqlStore::sqlite(conn)
    }

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        node_storage(test_store(sqlite))
    }

    fn chat(topic: &str) -> VizierSession {
        VizierSession(
            "a1".into(),
            VizierChannelId::HTTP("ana".into(), "webui".into()),
            Some(topic.into()),
        )
    }

    fn at(seconds: i64) -> Timestamp {
        from_millis(1_800_000_000_000 + seconds * 1000)
    }

    fn entry(id: &str, created: i64) -> LearningEntry {
        LearningEntry {
            id: id.into(),
            agent_id: "a1".into(),
            session: chat("t"),
            learned: vec!["Releases are tagged from develop.".into()],
            noticed: vec![],
            created_at: at(created),
            reviewed_by: None,
            reviewed_at: None,
        }
    }

    fn done(seq: i64, entry: Option<LearningEntry>, more_left: bool) -> Finished {
        Finished {
            reflected_seq: seq,
            entry,
            more_left,
        }
    }

    async fn state(storage: &SqlStorage, chat: &VizierSession) -> LearningProgress {
        storage.learning_progress(chat).await.unwrap().unwrap()
    }

    #[tokio::test]
    async fn learning_a_chat_is_due_claimed_once_and_finished() {
        let (storage, _dir) = setup();
        let c = chat("t");
        assert_eq!(storage.learning_next_due("a1", at(0)).await.unwrap(), None);

        storage.learning_make_due(&c, at(180)).await.unwrap();
        assert_eq!(storage.learning_next_due("a1", at(0)).await.unwrap(), Some(at(180)));
        assert!(storage.learning_due("a1", at(179)).await.unwrap().is_empty());
        assert!(storage.learning_claim(&c, at(179)).await.unwrap().is_none());

        let claimed = storage.learning_claim(&c, at(180)).await.unwrap().unwrap();
        assert!(claimed.running);
        assert_eq!(claimed.due_at, None);
        assert!(claimed.reflection_id.is_some());
        assert!(storage.learning_claim(&c, at(180)).await.unwrap().is_none());
        assert_eq!(storage.learning_next_due("a1", at(0)).await.unwrap(), None);

        storage
            .learning_finish(&c, done(7, Some(entry("r1", 190)), false), at(190))
            .await
            .unwrap();

        let after = state(&storage, &c).await;
        assert_eq!(after.reflected_seq, Some(7));
        assert_eq!((after.running, after.due_at, after.attempts), (false, None, 0));
        assert_eq!(after.reflection_id, None);
        assert_eq!(
            storage.learning_entry("a1", "r1").await.unwrap(),
            Some(entry("r1", 190))
        );
    }

    #[tokio::test]
    async fn learning_due_chats_come_longest_waiting_first() {
        let (storage, _dir) = setup();
        storage.learning_make_due(&chat("late"), at(20)).await.unwrap();
        storage.learning_make_due(&chat("early"), at(10)).await.unwrap();

        let due = storage.learning_due("a1", at(30)).await.unwrap();

        let order: Vec<_> = due.iter().filter_map(|p| p.session.2.clone()).collect();
        assert_eq!(order, ["early", "late"]);
        assert!(storage.learning_due("other", at(30)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn learning_a_finished_chat_is_due_again_for_a_new_turn_or_what_is_left() {
        let (storage, _dir) = setup();
        let c = chat("t");

        // A turn ended while it ran: its time is kept.
        storage.learning_make_due(&c, at(0)).await.unwrap();
        storage.learning_claim(&c, at(0)).await.unwrap().unwrap();
        storage.learning_make_due(&c, at(500)).await.unwrap();
        storage.learning_finish(&c, done(1, None, true), at(100)).await.unwrap();
        assert_eq!(state(&storage, &c).await.due_at, Some(at(500)));

        // Part of the chat is left: due at once.
        storage.learning_claim(&c, at(500)).await.unwrap().unwrap();
        storage.learning_finish(&c, done(2, None, true), at(600)).await.unwrap();
        assert_eq!(state(&storage, &c).await.due_at, Some(at(600)));
    }

    #[tokio::test]
    async fn learning_a_failing_chat_is_retried_twice_and_then_left() {
        let (storage, _dir) = setup();
        let c = chat("t");
        storage.learning_make_due(&c, at(0)).await.unwrap();

        let id = storage.learning_claim(&c, at(0)).await.unwrap().unwrap().reflection_id;
        storage.learning_fail(&c, Failure::Error, at(10)).await.unwrap();
        let first = state(&storage, &c).await;
        assert_eq!((first.due_at, first.attempts, first.running), (Some(at(70)), 1, false));

        let retry = storage.learning_claim(&c, at(70)).await.unwrap().unwrap();
        assert_eq!(retry.reflection_id, id, "a retry is the same stretch");
        storage.learning_fail(&c, Failure::Error, at(80)).await.unwrap();
        let second = state(&storage, &c).await;
        assert_eq!((second.due_at, second.attempts), (Some(at(380)), 2));

        storage.learning_claim(&c, at(380)).await.unwrap().unwrap();
        storage.learning_fail(&c, Failure::Error, at(390)).await.unwrap();
        let third = state(&storage, &c).await;
        assert_eq!((third.due_at, third.attempts), (None, 3));

        // The next turn starts over.
        storage.learning_make_due(&c, at(900)).await.unwrap();
        let again = state(&storage, &c).await;
        assert_eq!((again.due_at, again.attempts), (Some(at(900)), 0));
    }

    #[tokio::test]
    async fn learning_a_rate_limit_waits_without_counting() {
        let (storage, _dir) = setup();
        let c = chat("t");
        storage.learning_make_due(&c, at(0)).await.unwrap();

        for round in 0..4 {
            let now = at(round * 1000);
            storage.learning_claim(&c, now).await.unwrap().unwrap();
            storage.learning_fail(&c, Failure::RateLimited, now).await.unwrap();
            let after = state(&storage, &c).await;
            assert_eq!(after.attempts, 0);
            assert_eq!(after.due_at, Some(now + Duration::from_secs(300)));
        }
    }

    #[tokio::test]
    async fn learning_a_failure_keeps_the_time_a_turn_set() {
        let (storage, _dir) = setup();
        let c = chat("t");
        storage.learning_make_due(&c, at(0)).await.unwrap();
        storage.learning_claim(&c, at(0)).await.unwrap().unwrap();
        storage.learning_make_due(&c, at(500)).await.unwrap();

        storage.learning_fail(&c, Failure::Error, at(10)).await.unwrap();

        let after = state(&storage, &c).await;
        assert_eq!((after.due_at, after.attempts, after.running), (Some(at(500)), 0, false));
    }

    #[tokio::test]
    async fn learning_a_stopped_reflection_is_due_again_without_a_failure() {
        let (storage, _dir) = setup();
        let (one, two) = (chat("one"), chat("two"));
        for c in [&one, &two] {
            storage.learning_make_due(c, at(0)).await.unwrap();
            storage.learning_claim(c, at(0)).await.unwrap().unwrap();
        }

        storage.learning_release(&one, at(50)).await.unwrap();
        assert_eq!(state(&storage, &one).await.due_at, Some(at(50)));
        assert!(state(&storage, &two).await.running);

        assert_eq!(storage.learning_release_running("a1", at(60)).await.unwrap(), 1);
        let two = state(&storage, &two).await;
        assert_eq!((two.running, two.due_at, two.attempts), (false, Some(at(60)), 0));
    }

    fn change(name: &str, seq: i64) -> LearningChange {
        LearningChange {
            kind: ChangeKind::Memory,
            action: ChangeAction::Updated,
            bundle: "default".into(),
            name: name.into(),
            seq,
        }
    }

    #[tokio::test]
    async fn learning_changes_lead_from_a_version_to_its_entry() {
        let (storage, _dir) = setup();
        let c = chat("t");
        storage.learning_record_change("a1", "r1", &change("trip", 2)).await.unwrap();
        storage.learning_record_change("a1", "r1", &change("trip", 2)).await.unwrap();
        storage.learning_record_change("a1", "r2", &change("trip", 3)).await.unwrap();

        assert_eq!(storage.learning_changes("a1", "r1").await.unwrap(), [change("trip", 2)]);
        // No entry yet, so no version leads anywhere.
        let versions = || storage.learning_versions("a1", ChangeKind::Memory, "default", "trip");
        assert!(versions().await.unwrap().is_empty());

        storage.learning_make_due(&c, at(0)).await.unwrap();
        storage.learning_finish(&c, done(1, Some(entry("r1", 10)), false), at(10)).await.unwrap();

        assert_eq!(versions().await.unwrap(), [(2, "r1".to_string())]);
    }

    #[tokio::test]
    async fn learning_entries_are_paged_and_reviewed_once() {
        let (storage, _dir) = setup();
        let c = chat("t");
        storage.learning_make_due(&c, at(0)).await.unwrap();
        for (id, created) in [("r1", 10), ("r2", 20), ("r3", 30)] {
            storage
                .learning_finish(&c, done(1, Some(entry(id, created)), false), at(created))
                .await
                .unwrap();
        }
        let ids = |entries: Vec<LearningEntry>| {
            entries.into_iter().map(|e| e.id).collect::<Vec<_>>()
        };

        assert_eq!(ids(storage.learning_entries("a1", None, 2).await.unwrap()), ["r3", "r2"]);
        assert_eq!(
            ids(storage.learning_entries("a1", Some(at(20)), 5).await.unwrap()),
            ["r1"]
        );
        assert_eq!(ids(storage.learning_unreviewed("a1", at(30)).await.unwrap()), ["r1", "r2"]);
        assert_eq!(storage.learning_unreviewed_count("a1").await.unwrap(), 3);

        storage.learning_mark_reviewed("a1", &["r1".into()], "c1", at(40)).await.unwrap();
        storage.learning_mark_reviewed("a1", &["r1".into()], "c2", at(50)).await.unwrap();

        let reviewed = storage.learning_entry("a1", "r1").await.unwrap().unwrap();
        assert_eq!(reviewed.reviewed_by.as_deref(), Some("c1"));
        assert_eq!(reviewed.reviewed_at, Some(at(40)));
        assert_eq!(storage.learning_unreviewed_count("a1").await.unwrap(), 2);
        assert!(storage.learning_entry("other", "r1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn learning_history_comes_from_the_checkpoint_before_what_was_read() {
        use crate::schema::{SessionHistory, SessionHistoryContent};
        use crate::storage::history::HistoryStorage;

        let (storage, _dir) = setup();
        let c = chat("t");
        let command = |text: &str| SessionHistoryContent::Command(text.into());
        // Written in one tight loop, so several share a millisecond; `seq` orders them.
        for text in ["a", "b"] {
            storage.save_session_history(c.clone(), command(text)).await.unwrap();
        }
        storage.save_checkpoint(c.clone(), Some("one".into())).await.unwrap();
        for text in ["c", "d"] {
            storage.save_session_history(c.clone(), command(text)).await.unwrap();
        }
        let texts = |rows: &[SessionHistory]| {
            rows.iter()
                .map(|row| match &row.content {
                    SessionHistoryContent::Command(text) => text.clone(),
                    SessionHistoryContent::Checkpoint(_) => "|".into(),
                    _ => "?".into(),
                })
                .collect::<String>()
        };
        let read = |after, since| storage.list_session_history_for_learning(&c, after, since);

        let (after, rows) = read(None, None).await.unwrap();
        assert_eq!((after, texts(&rows).as_str()), (0, "ab|cd"));
        let checkpoint = rows[2].seq.unwrap();

        // Read up to before the checkpoint: the whole chat is needed still.
        let (_, rows) = read(rows[1].seq, None).await.unwrap();
        assert_eq!(texts(&rows), "ab|cd");
        // Read past it: from the checkpoint on.
        let (_, rows) = read(Some(checkpoint), None).await.unwrap();
        assert_eq!(texts(&rows), "|cd");

        // Without a point read, what was written up to then counts as read.
        let newest = rows.last().unwrap();
        let (after, _) = read(None, Some(newest.timestamp)).await.unwrap();
        assert_eq!(Some(after), newest.seq);
        let (after, _) = read(None, Some(at(-10_000_000))).await.unwrap();
        assert_eq!(after, 0);
    }

    crate::postgres_tests!(
        learning_a_chat_is_due_claimed_once_and_finished,
        learning_due_chats_come_longest_waiting_first,
        learning_a_finished_chat_is_due_again_for_a_new_turn_or_what_is_left,
        learning_a_failing_chat_is_retried_twice_and_then_left,
        learning_a_rate_limit_waits_without_counting,
        learning_a_failure_keeps_the_time_a_turn_set,
        learning_a_stopped_reflection_is_due_again_without_a_failure,
        learning_changes_lead_from_a_version_to_its_entry,
        learning_entries_are_paged_and_reviewed_once,
        learning_history_comes_from_the_checkpoint_before_what_was_read,
    );
}
