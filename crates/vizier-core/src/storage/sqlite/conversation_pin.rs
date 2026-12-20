//! `conversation_pin`: one row per pinned conversation per person.

use anyhow::Result;

use crate::storage::{
    conversation_pin::ConversationPinStorage,
    sql::params,
    sqlite::SqlStorage,
};

pub(crate) fn init_conversation_pin_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS conversation_pin (
            user_id   TEXT NOT NULL REFERENCES "user"(user_id) ON DELETE CASCADE,
            agent_id  TEXT NOT NULL,
            channel   TEXT NOT NULL,
            pinned_at TEXT NOT NULL,
            PRIMARY KEY (user_id, agent_id, channel)
        );
        "#,
    )?;
    Ok(())
}

#[async_trait::async_trait]
impl ConversationPinStorage for SqlStorage {
    async fn pinned_channels(&self, user_id: &str, agent_id: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT channel FROM conversation_pin WHERE user_id = ?1 AND agent_id = ?2")?;
        let rows = stmt.query_map(params![user_id, agent_id], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    async fn set_conversation_pin(&self, user_id: &str, agent_id: &str, channel: &str, pinned: bool) -> Result<()> {
        let conn = self.conn.lock()?;
        if pinned {
            conn.execute(
                "INSERT INTO conversation_pin (user_id, agent_id, channel, pinned_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(user_id, agent_id, channel) DO NOTHING",
                params![user_id, agent_id, channel, crate::time::stored_now()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM conversation_pin WHERE user_id = ?1 AND agent_id = ?2 AND channel = ?3",
                params![user_id, agent_id, channel],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "conversation_pin_tests.rs"]
mod tests;
