//! `pinned_conversation`: one row per pinned conversation per person.

use anyhow::Result;

use crate::storage::{
    conversation_pin::ConversationPinStorage,
    sql::params,
    sqlite::SqlStorage,
};

pub(crate) fn init_conversation_pin_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS pinned_conversation (
            user_id      TEXT NOT NULL REFERENCES "user"(user_id) ON DELETE CASCADE,
            agent_id     TEXT NOT NULL,
            conversation TEXT NOT NULL,
            pinned_at    TEXT NOT NULL,
            PRIMARY KEY (user_id, agent_id, conversation)
        );
        "#,
    )?;
    Ok(())
}

#[async_trait::async_trait]
impl ConversationPinStorage for SqlStorage {
    async fn pinned_conversations(&self, user_id: &str, agent_id: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT conversation FROM pinned_conversation WHERE user_id = ?1 AND agent_id = ?2")?;
        let rows = stmt.query_map(params![user_id, agent_id], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    async fn set_conversation_pin(&self, user_id: &str, agent_id: &str, conversation: &str, pinned: bool) -> Result<()> {
        let conn = self.conn.lock()?;
        if pinned {
            conn.execute(
                "INSERT INTO pinned_conversation (user_id, agent_id, conversation, pinned_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(user_id, agent_id, conversation) DO NOTHING",
                params![user_id, agent_id, conversation, crate::time::stored_now()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM pinned_conversation WHERE user_id = ?1 AND agent_id = ?2 AND conversation = ?3",
                params![user_id, agent_id, conversation],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "conversation_pin_tests.rs"]
mod tests;
