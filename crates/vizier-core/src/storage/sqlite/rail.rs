//! `rail_arrangement`: one row per person holding their whole arrangement as JSON. It is always
//! read and written whole, so a change is one atomic write.

use anyhow::{Context, Result};

use crate::storage::{
    rail::{RailArrangement, RailEntry, RailStorage},
    sql::{self, OptionalExtension, params},
    sqlite::SqlStorage,
};

pub(crate) fn init_rail_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS rail_arrangement (
            user_id    TEXT PRIMARY KEY REFERENCES "user"(user_id) ON DELETE CASCADE,
            body       TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        "#,
    )?;
    Ok(())
}

fn read(conn: &sql::Connection, user_id: &str) -> Result<Option<RailArrangement>> {
    let body: Option<String> = conn
        .query_row(
            "SELECT body FROM rail_arrangement WHERE user_id = ?1",
            params![user_id],
            |row| row.get(0),
        )
        .optional()?;
    body.map(|text| serde_json::from_str(&text).context("the stored rail arrangement is not valid"))
        .transpose()
}

#[async_trait::async_trait]
impl RailStorage for SqlStorage {
    async fn get_rail(&self, user_id: &str) -> Result<Option<RailArrangement>> {
        let conn = self.conn.lock()?;
        read(&conn, user_id)
    }

    async fn update_rail(
        &self,
        user_id: &str,
        agents: Option<Vec<RailEntry>>,
        apps: Option<Vec<RailEntry>>,
    ) -> Result<RailArrangement> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let mut rail = read(&tx, user_id)?.unwrap_or_default();
        if let Some(agents) = agents {
            rail.agents = agents;
        }
        if let Some(apps) = apps {
            rail.apps = apps;
        }
        tx.execute(
            "INSERT INTO rail_arrangement (user_id, body, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(user_id) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at",
            params![user_id, serde_json::to_string(&rail)?, crate::time::stored_now()],
        )?;
        tx.commit()?;
        Ok(rail)
    }
}

#[cfg(test)]
#[path = "rail_tests.rs"]
mod tests;
