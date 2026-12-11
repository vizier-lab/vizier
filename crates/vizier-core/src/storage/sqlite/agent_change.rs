//! `agent_change`: one row per change, kept when the agent it is about is deleted.

use anyhow::{Context, Result};

use crate::{
    schema::agent_change::{AgentChange, AgentChangeAction},
    storage::{
        agent_change::AgentChangeStorage,
        sql::{self, params},
        sqlite::SqlStorage,
    },
    time::Timestamp,
};

pub(crate) fn init_agent_change_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS agent_change (
            id             TEXT PRIMARY KEY,
            agent_id       TEXT NOT NULL,
            agent_name     TEXT NOT NULL,
            owner_id       TEXT,
            asked_by       TEXT NOT NULL,
            asked_by_name  TEXT NOT NULL,
            via_agent_id   TEXT NOT NULL,
            via_agent_name TEXT NOT NULL,
            session        TEXT NOT NULL,
            action         TEXT NOT NULL,
            target         TEXT,
            fields         TEXT NOT NULL,
            at             TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_agent_change_owner ON agent_change(owner_id, at DESC);
        CREATE INDEX IF NOT EXISTS idx_agent_change_asked_by ON agent_change(asked_by, at DESC);
        CREATE INDEX IF NOT EXISTS idx_agent_change_agent ON agent_change(agent_id, at DESC);
        "#,
    )?;
    Ok(())
}

/// A row as text; what it means is checked outside the query.
struct Row {
    change: AgentChange,
    action: String,
    fields: String,
    at: String,
}

fn row(row: &sql::Row) -> sql::Result<Row> {
    Ok(Row {
        change: AgentChange {
            id: row.get(0)?,
            agent_id: row.get(1)?,
            agent_name: row.get(2)?,
            owner_id: row.get(3)?,
            asked_by: row.get(4)?,
            asked_by_name: row.get(5)?,
            via_agent_id: row.get(6)?,
            via_agent_name: row.get(7)?,
            session: row.get(8)?,
            action: AgentChangeAction::Edited,
            target: row.get(10)?,
            fields: vec![],
            at: crate::time::epoch(),
        },
        action: row.get(9)?,
        fields: row.get(11)?,
        at: row.get(12)?,
    })
}

impl Row {
    fn read(self) -> Result<AgentChange> {
        let at = chrono::DateTime::parse_from_rfc3339(&self.at).context("a change's stored time is not valid")?;
        Ok(AgentChange {
            action: AgentChangeAction::parse(&self.action)
                .with_context(|| format!("unknown agent change '{}'", self.action))?,
            fields: serde_json::from_str(&self.fields).context("a change's stored fields are not valid")?,
            at: at.with_timezone(&chrono::Local),
            ..self.change
        })
    }
}

#[async_trait::async_trait]
impl AgentChangeStorage for SqlStorage {
    async fn record_agent_change(&self, change: &AgentChange) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO agent_change (id, agent_id, agent_name, owner_id, asked_by, asked_by_name, \
             via_agent_id, via_agent_name, session, action, target, fields, at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                change.id,
                change.agent_id,
                change.agent_name,
                change.owner_id,
                change.asked_by,
                change.asked_by_name,
                change.via_agent_id,
                change.via_agent_name,
                change.session,
                change.action.as_str(),
                change.target,
                serde_json::to_string(&change.fields)?,
                crate::time::stored(change.at)
            ],
        )?;
        Ok(())
    }

    async fn list_agent_changes(
        &self,
        viewer: &str,
        all: bool,
        agent_id: Option<&str>,
        before: Option<(Timestamp, String)>,
        limit: usize,
    ) -> Result<Vec<AgentChange>> {
        let (before_at, before_id) = match &before {
            Some((at, id)) => (Some(crate::time::stored(*at)), Some(id.clone())),
            None => (None, None),
        };
        // Nobody is named: every row.
        let viewer = (!all).then_some(viewer);
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, agent_id, agent_name, owner_id, asked_by, asked_by_name, via_agent_id, \
             via_agent_name, session, action, target, fields, at FROM agent_change \
             WHERE (CAST(?1 AS TEXT) IS NULL OR owner_id = ?1 OR asked_by = ?1) \
             AND (CAST(?2 AS TEXT) IS NULL OR agent_id = ?2) \
             AND (CAST(?3 AS TEXT) IS NULL OR at < ?3 OR (at = ?3 AND id < ?4)) \
             ORDER BY at DESC, id DESC LIMIT ?5",
        )?;
        let rows = stmt
            .query_map(params![viewer, agent_id, before_at, before_id, limit as i64], row)?
            .collect::<sql::Result<Vec<_>>>()?;
        rows.into_iter().map(Row::read).collect()
    }
}

#[cfg(test)]
#[path = "agent_change_tests.rs"]
mod tests;
