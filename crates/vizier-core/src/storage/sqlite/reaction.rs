use crate::storage::sql::{self, OptionalExtension, params};
use anyhow::Result;


use crate::{
    schema::{ReactionEntry, ReactorKind, SessionHistory},
    storage::{
        fence::Scope,
        reaction::{Platform, ReactionStorage, Reactor},
        sqlite::{
            SqlStorage,
            history::{fill_client_calls, fill_question_sets, fill_reactions, fill_reply_audio, fill_ui_pages, history_row, parse_history_row},
        },
    },
};

impl SqlStorage {
    fn fence_agent_reactor(&self, conn: &sql::Connection, reactor: &Reactor) -> Result<()> {
        match reactor.kind {
            ReactorKind::Agent => {
                super::fence::check_fence(conn, &self.fences, &Scope::Agent(reactor.id.clone()))
            }
            ReactorKind::Person => Ok(()),
        }
    }
}

#[async_trait::async_trait]
impl ReactionStorage for SqlStorage {
    async fn add_reaction(&self, history_uid: &str, reactor: &Reactor, emoji: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        self.fence_agent_reactor(&tx, reactor)?;
        tx.execute(
            "INSERT INTO message_reaction
                (history_uid, reactor_kind, reactor_id, reactor_name, emoji, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO NOTHING",
            params![
                history_uid,
                reactor.kind.as_str(),
                reactor.id,
                reactor.name,
                emoji,
                crate::time::now().timestamp_millis()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    async fn remove_reaction(
        &self,
        history_uid: &str,
        reactor: &Reactor,
        emoji: &str,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        self.fence_agent_reactor(&tx, reactor)?;
        tx.execute(
            "DELETE FROM message_reaction
             WHERE history_uid = ?1 AND reactor_kind = ?2 AND reactor_id = ?3 AND emoji = ?4",
            params![history_uid, reactor.kind.as_str(), reactor.id, emoji],
        )?;
        tx.commit()?;
        Ok(())
    }

    async fn clear_reactions(&self, history_uid: &str, emoji: Option<&str>) -> Result<()> {
        let conn = self.conn.lock()?;
        match emoji {
            Some(emoji) => conn.execute(
                "DELETE FROM message_reaction WHERE history_uid = ?1 AND emoji = ?2",
                params![history_uid, emoji],
            )?,
            None => conn.execute(
                "DELETE FROM message_reaction WHERE history_uid = ?1",
                params![history_uid],
            )?,
        };
        Ok(())
    }

    async fn list_reactions(&self, history_uid: &str) -> Result<Vec<ReactionEntry>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT reactor_id, reactor_name, emoji, reactor_kind FROM message_reaction
             WHERE history_uid = ?1 ORDER BY added_at, rowid",
        )?;
        let reactions = stmt
            .query_map(params![history_uid], |row| {
                Ok(ReactionEntry {
                    user_id: row.get(0)?,
                    user_name: row.get(1)?,
                    emoji: row.get(2)?,
                    kind: ReactorKind::from_stored(&row.get::<_, String>(3)?),
                })
            })?
            .collect::<sql::Result<Vec<_>>>()?;
        Ok(reactions)
    }

    async fn link_platform_messages(
        &self,
        agent_id: &str,
        platform: Platform,
        chat_id: &str,
        message_ids: &[String],
        history_uid: &str,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        for message_id in message_ids {
            tx.execute(
                "INSERT INTO platform_message_link
                    (agent_id, platform, chat_id, message_id, history_uid)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (agent_id, platform, chat_id, message_id)
                 DO UPDATE SET history_uid = excluded.history_uid",
                params![
                    agent_id,
                    platform.as_str(),
                    chat_id,
                    message_id,
                    history_uid
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn find_linked_message(
        &self,
        agent_id: &str,
        platform: Platform,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Option<SessionHistory>> {
        let conn = self.conn.lock()?;
        let row = conn
            .query_row(
                "SELECT h.data, h.seq FROM platform_message_link l
                 JOIN session_history h ON h.uid = l.history_uid
                 WHERE l.agent_id = ?1 AND l.platform = ?2 AND l.chat_id = ?3 AND l.message_id = ?4",
                params![agent_id, platform.as_str(), chat_id, message_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        with_reactions(&conn, row)
    }

    async fn get_history_entry(&self, history_uid: &str) -> Result<Option<SessionHistory>> {
        let conn = self.conn.lock()?;
        let row = conn
            .query_row(
                "SELECT data, seq FROM session_history WHERE uid = ?1",
                params![history_uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        with_reactions(&conn, row)
    }

    async fn save_reply_audio(
        &self,
        history_uid: &str,
        audio: &crate::schema::VizierAttachment,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO reply_audio (history_uid, attachment, added_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (history_uid) DO UPDATE SET attachment = excluded.attachment,
                 added_at = excluded.added_at",
            params![
                history_uid,
                serde_json::to_string(audio)?,
                crate::time::now().timestamp_millis()
            ],
        )?;
        let entry = tx
            .query_row("SELECT data, seq FROM session_history WHERE uid = ?1", params![history_uid], history_row)
            .optional()?;
        if let Some(entry) = entry.and_then(parse_history_row) {
            super::upload::link_attachment(&tx, &entry.vizier_session, audio)?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn with_reactions(
    conn: &sql::Connection,
    row: Option<(String, Option<i64>)>,
) -> Result<Option<SessionHistory>> {
    let Some(mut entry) = row.and_then(parse_history_row) else {
        return Ok(None);
    };
    fill_reactions(conn, std::slice::from_mut(&mut entry))?;
    fill_client_calls(conn, std::slice::from_mut(&mut entry))?;
    fill_question_sets(conn, std::slice::from_mut(&mut entry))?;
    fill_ui_pages(conn, std::slice::from_mut(&mut entry))?;
    fill_reply_audio(conn, std::slice::from_mut(&mut entry))?;
    Ok(Some(entry))
}

#[cfg(test)]
mod tests {
    use crate::storage::sql::SqlStore;
    use rusqlite::Connection;

    use super::*;
    use crate::schema::{
        SessionHistoryContent, VizierChannelId, VizierResponse, VizierResponseContent,
        VizierSession,
    };
    use crate::storage::{
        history::HistoryStorage,
        sqlite::{init_history_schema, init_reaction_schema},
    };

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::tests_support::test_store(|| {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            init_history_schema(&conn).unwrap();
            init_reaction_schema(&conn).unwrap();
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

    async fn reply(storage: &SqlStorage) -> String {
        storage
            .save_session_history(
                session(),
                SessionHistoryContent::Response(VizierResponse {
                    timestamp: crate::time::now(),
                    content: VizierResponseContent::Message {
                        content: "hello".to_string(),
                        stats: None,
                    },
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
    }

    fn alice() -> Reactor {
        Reactor {
            kind: ReactorKind::Person,
            id: "alice".to_string(),
            name: Some("Alice".to_string()),
        }
    }

    fn emojis(reactions: &[ReactionEntry]) -> Vec<&str> {
        reactions.iter().map(|r| r.emoji.as_str()).collect()
    }

    #[tokio::test]
    async fn a_reply_with_a_recording_reads_as_an_audio_reply() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        let audio = crate::schema::VizierAttachment {
            filename: "live_reply.wav".into(),
            content: crate::schema::VizierAttachmentContent::Local("/files/x".into()),
        };
        storage.save_reply_audio(&uid, &audio).await.unwrap();
        // Saving again replaces, never duplicates.
        storage.save_reply_audio(&uid, &audio).await.unwrap();

        let entry = storage.get_history_entry(&uid).await.unwrap().unwrap();
        match entry.content {
            SessionHistoryContent::Response(VizierResponse {
                content: VizierResponseContent::AudioReply(att, text, _),
                ..
            }) => {
                assert_eq!(att.filename, "live_reply.wav");
                assert_eq!(text.as_deref(), Some("hello"), "the reply's text is the transcript");
            }
            other => panic!("expected an audio reply, got {other:?}"),
        }

        let listed = storage.list_session_history(session(), None, None, None).await.unwrap();
        assert!(
            listed.iter().any(|e| matches!(
                &e.content,
                SessionHistoryContent::Response(VizierResponse { content: VizierResponseContent::AudioReply(..), .. })
            )),
            "a list read fills it the same way"
        );
    }

    #[tokio::test]
    async fn a_reply_without_a_recording_stays_text() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        let entry = storage.get_history_entry(&uid).await.unwrap().unwrap();
        assert!(matches!(
            entry.content,
            SessionHistoryContent::Response(VizierResponse { content: VizierResponseContent::Message { .. }, .. })
        ));
    }

    #[tokio::test]
    async fn adding_twice_keeps_one_row() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();
        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();

        let reactions = storage.list_reactions(&uid).await.unwrap();
        assert_eq!(reactions.len(), 1);
        assert_eq!(reactions[0].user_id, "alice");
        assert_eq!(reactions[0].user_name.as_deref(), Some("Alice"));
    }

    /// FR-002: a remove is never a toggle.
    #[tokio::test]
    async fn removing_an_absent_reaction_never_adds_one() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        storage.remove_reaction(&uid, &alice(), "👍").await.unwrap();
        assert!(storage.list_reactions(&uid).await.unwrap().is_empty());

        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();
        storage.remove_reaction(&uid, &alice(), "👍").await.unwrap();
        assert!(storage.list_reactions(&uid).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_agent_and_a_person_of_one_id_are_kept_apart() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        let agent = Reactor { kind: ReactorKind::Agent, ..alice() };
        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();
        storage.add_reaction(&uid, &agent, "👍").await.unwrap();
        let kinds = |list: &[ReactionEntry]| list.iter().map(|r| r.kind).collect::<Vec<_>>();
        let both = vec![ReactorKind::Person, ReactorKind::Agent];
        assert_eq!(kinds(&storage.list_reactions(&uid).await.unwrap()), both);
        let listed = storage.list_session_history(session(), None, None, None).await.unwrap();
        assert_eq!(kinds(&listed[0].reactions), both);

        storage.remove_reaction(&uid, &agent, "👍").await.unwrap();
        assert_eq!(kinds(&storage.list_reactions(&uid).await.unwrap()), vec![ReactorKind::Person]);
    }

    #[tokio::test]
    async fn a_table_without_the_kind_is_rebuilt_once() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        let conn = storage.conn.lock().unwrap();
        conn.execute_batch(
            "DROP TABLE message_reaction;
             CREATE TABLE message_reaction (
                history_uid  TEXT NOT NULL REFERENCES session_history(uid) ON DELETE CASCADE,
                reactor_id   TEXT NOT NULL,
                reactor_name TEXT,
                emoji        TEXT NOT NULL,
                added_at     INTEGER NOT NULL,
                PRIMARY KEY (history_uid, reactor_id, emoji)
             );",
        )
        .unwrap();
        for emoji in ["👍", "🎉"] {
            conn.execute(
                "INSERT INTO message_reaction VALUES (?1, 'alice', 'Alice', ?2, 7)",
                params![uid, emoji],
            )
            .unwrap();
        }
        for _ in 0..2 {
            conn.with_rusqlite(init_reaction_schema).unwrap().unwrap();
        }
        drop(conn);

        let reactions = storage.list_reactions(&uid).await.unwrap();
        assert_eq!(emojis(&reactions), vec!["👍", "🎉"]);
        assert!(reactions.iter().all(|r| r.kind == ReactorKind::Person));
        assert_eq!(reactions[0].user_name.as_deref(), Some("Alice"));
        // The new key is in place, not only the column.
        let agent = Reactor { kind: ReactorKind::Agent, ..alice() };
        storage.add_reaction(&uid, &agent, "👍").await.unwrap();
        assert_eq!(storage.list_reactions(&uid).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn clearing_one_emoji_leaves_the_others() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        let bob = Reactor {
            kind: ReactorKind::Person,
            id: "bob".to_string(),
            name: None,
        };
        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();
        storage.add_reaction(&uid, &bob, "👍").await.unwrap();
        storage.add_reaction(&uid, &alice(), "🎉").await.unwrap();

        storage.clear_reactions(&uid, Some("👍")).await.unwrap();
        assert_eq!(
            emojis(&storage.list_reactions(&uid).await.unwrap()),
            vec!["🎉"]
        );

        storage.clear_reactions(&uid, None).await.unwrap();
        assert!(storage.list_reactions(&uid).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn platform_links_resolve_to_their_entry() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        storage
            .link_platform_messages(
                "agent-1",
                Platform::Discord,
                "chan",
                &["m1".to_string(), "m2".to_string()],
                &uid,
            )
            .await
            .unwrap();
        storage.add_reaction(&uid, &alice(), "👍").await.unwrap();

        for message_id in ["m1", "m2"] {
            let entry = storage
                .find_linked_message("agent-1", Platform::Discord, "chan", message_id)
                .await
                .unwrap()
                .expect("linked");
            assert_eq!(entry.uid, uid);
            assert_eq!(emojis(&entry.reactions), vec!["👍"]);
        }

        for (platform, chat, message) in [
            (Platform::Discord, "chan", "m3"),
            (Platform::Telegram, "chan", "m1"),
            (Platform::Discord, "other", "m1"),
        ] {
            assert!(
                storage
                    .find_linked_message("agent-1", platform, chat, message)
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        assert!(
            storage
                .find_linked_message("agent-2", Platform::Discord, "chan", "m1")
                .await
                .unwrap()
                .is_none()
        );

        let entry = storage.get_history_entry(&uid).await.unwrap().unwrap();
        assert_eq!(entry.vizier_session, session());
        assert!(storage.get_history_entry("nope").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn blob_reactions_move_into_the_table_once() {
        let (storage, _dir) = setup();
        let uid = reply(&storage).await;
        {
            let conn = storage.conn.lock().unwrap();
            conn.execute(
                "UPDATE session_history
                    SET data = json_set(data, '$.reactions', json('[{\"user_id\":\"a\",\"emoji\":\"👍\"}]'))
                  WHERE uid = ?1",
                params![uid],
            )
            .unwrap();
        }

        for _ in 0..2 {
            let conn = storage.conn.lock().unwrap();
            conn.with_rusqlite(init_reaction_schema).unwrap().unwrap();

            let rows: i64 = conn
                .query_row("SELECT COUNT(*) FROM message_reaction", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(rows, 1);
            let blob: String = conn
                .query_row(
                    "SELECT json_extract(data, '$.reactions') FROM session_history WHERE uid = ?1",
                    params![uid],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(blob, "[]");
        }

        let list = storage
            .list_session_history(session(), None, None, None)
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].reactions.len(), 1);
        assert_eq!(list[0].reactions[0].user_id, "a");
        assert_eq!(list[0].reactions[0].emoji, "👍");
        assert_eq!(list[0].reactions[0].user_name, None);
    }

    crate::postgres_tests!(
        adding_twice_keeps_one_row,
        removing_an_absent_reaction_never_adds_one,
        an_agent_and_a_person_of_one_id_are_kept_apart,
        clearing_one_emoji_leaves_the_others,
        platform_links_resolve_to_their_entry,
    );
}
