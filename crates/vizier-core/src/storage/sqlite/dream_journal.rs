use crate::time::Timestamp;
use crate::storage::sql::params;
use anyhow::Result;

use crate::schema::{
    AgentId, DreamStage,
    dream_journal::{DreamEntryStub, DreamJournalEntry, DreamRevision, revision_kind},
};
use crate::storage::{dream_journal::DreamJournalStorage, sqlite::SqlStorage};

#[async_trait::async_trait]
impl DreamJournalStorage for SqlStorage {
    async fn list_dream_function_versions(
        &self,
        agent_id: AgentId,
        cycle_id: &str,
    ) -> Result<Vec<(String, i64)>> {
        let rows = self.conn.lock()?.query_all(
            "SELECT name, seq FROM custom_tool_version \
             WHERE agent_id = ?1 AND actor_kind = 'dream' AND dream_cycle_id = ?2 \
             ORDER BY created_at, seq",
            params![agent_id, cycle_id],
        )?;
        rows.iter()
            .map(|row| Ok((row.get(0)?, row.get(1)?)))
            .collect()
    }

    async fn save_dream_entry(&self, entry: DreamJournalEntry) -> Result<()> {
        let data = serde_json::to_string(&entry)?;
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO dream_journal (id, agent_id, dream_cycle_id, stage, timestamp, data) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT (id) DO UPDATE SET agent_id = excluded.agent_id, \
             dream_cycle_id = excluded.dream_cycle_id, stage = excluded.stage, \
             timestamp = excluded.timestamp, data = excluded.data",
            params![
                entry.id,
                entry.agent_id,
                entry.dream_cycle_id,
                serde_json::to_string(&entry.stage)?.trim_matches('"'),
                entry.timestamp.timestamp_millis(),
                data
            ],
        )?;
        Ok(())
    }

    async fn list_dream_entries(
        &self,
        agent_id: AgentId,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> Result<Vec<DreamJournalEntry>> {
        let conn = self.conn.lock()?;
        // SQLite rejects OFFSET without LIMIT, and PostgreSQL a negative LIMIT; the largest
        // integer means no limit on both.
        let limit_val = limit.map_or(i64::MAX, |l| l as i64);
        let offset_val = offset.unwrap_or(0) as i64;

        let mut stmt = conn.prepare(
            "SELECT data FROM dream_journal WHERE agent_id = ?1 ORDER BY timestamp DESC LIMIT ?2 OFFSET ?3",
        )?;
        let entries = stmt
            .query_map(params![agent_id, limit_val, offset_val], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<DreamJournalEntry>(&data).ok())
            .collect();
        Ok(entries)
    }

    async fn get_dream_entry(
        &self,
        _agent_id: AgentId,
        entry_id: String,
    ) -> Result<Option<DreamJournalEntry>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM dream_journal WHERE id = ?1")?;
        let mut rows = stmt.query_map(params![entry_id], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn get_latest_dream_entry(
        &self,
        agent_id: AgentId,
        stage: DreamStage,
    ) -> Result<Option<DreamJournalEntry>> {
        let stage_str = serde_json::to_string(&stage)?.trim_matches('"').to_string();
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(
            "SELECT data FROM dream_journal WHERE agent_id = ?1 AND stage = ?2 ORDER BY timestamp DESC LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![agent_id, stage_str], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn list_dream_entries_by_cycle(
        &self,
        agent_id: AgentId,
        cycle_id: &str,
        stage: Option<DreamStage>,
    ) -> Result<Vec<DreamJournalEntry>> {
        let conn = self.conn.lock()?;
        let (sql, params): (String, Vec<Box<dyn crate::storage::sql::ToSql>>) = match stage {
            Some(s) => {
                let stage_str = serde_json::to_string(&s)?.trim_matches('"').to_string();
                (
                    "SELECT data FROM dream_journal WHERE agent_id = ?1 AND dream_cycle_id = ?2 AND stage = ?3 ORDER BY timestamp ASC".to_string(),
                    vec![
                        Box::new(agent_id) as Box<dyn crate::storage::sql::ToSql>,
                        Box::new(cycle_id.to_string()),
                        Box::new(stage_str),
                    ],
                )
            }
            None => (
                "SELECT data FROM dream_journal WHERE agent_id = ?1 AND dream_cycle_id = ?2 ORDER BY timestamp ASC".to_string(),
                vec![
                    Box::new(agent_id) as Box<dyn crate::storage::sql::ToSql>,
                    Box::new(cycle_id.to_string()),
                ],
            ),
        };

        let mut stmt = conn.prepare(&sql)?;
        let entries = stmt
            .query_map(
                crate::storage::sql::params_from_iter(params.iter()),
                |row| {
                    let data: String = row.get(0)?;
                    Ok(data)
                },
            )?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<DreamJournalEntry>(&data).ok())
            .collect();
        Ok(entries)
    }

    async fn list_dream_entry_stubs(
        &self,
        agent_id: AgentId,
        since: Timestamp,
    ) -> Result<Vec<DreamEntryStub>> {
        let conn = self.conn.lock()?;
        let json = conn.dialect();
        // `failed` is only stored when true. Read as text on both backends.
        let failed = format!(
            "CASE WHEN {} IS NULL THEN '' ELSE 'failed' END",
            json.json_text("data", &["failed"])
        );
        let mut stmt = conn.prepare(&format!(
            "SELECT dream_cycle_id, stage, timestamp, {}, {}, {}, {failed}
             FROM dream_journal
             WHERE agent_id = ?1 AND dream_cycle_id IS NOT NULL AND timestamp >= ?2
             ORDER BY timestamp ASC",
            json.json_text("data", &["source_sessions"]),
            json.json_text("data", &["provider_used"]),
            json.json_text("data", &["model_used"]),
        ))?;
        let rows = stmt
            .query_map(params![agent_id, since.timestamp_millis()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })?
            .filter_map(|r| r.ok())
            .filter_map(|(cycle_id, stage, ts, sources, provider, model, failed)| {
                Some(DreamEntryStub {
                    cycle_id,
                    stage: serde_json::from_value(serde_json::Value::String(stage)).ok()?,
                    timestamp: crate::time::from_millis_opt(ts)?,
                    source_sessions: sources
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default(),
                    provider,
                    model,
                    failed: !failed.is_empty(),
                })
            })
            .collect();
        Ok(rows)
    }

    async fn list_dream_revisions(
        &self,
        agent_id: AgentId,
        since: Timestamp,
    ) -> Result<Vec<DreamRevision>> {
        let conn = self.conn.lock()?;
        let since = since.timestamp_millis();
        let mut out = Vec::new();

        // Memory: `previous_deleted` is NULL when the document has no earlier revision.
        let mut stmt = conn.prepare(
            "SELECT r.bundle, r.path, r.seq, r.deleted, r.created_at, r.dream_cycle_id,
                    (SELECT p.deleted FROM memory_revision p
                      WHERE p.agent_id = r.agent_id AND p.bundle = r.bundle AND p.path = r.path AND p.seq < r.seq
                      ORDER BY p.seq DESC LIMIT 1)
             FROM memory_revision r
             WHERE r.agent_id = ?1 AND r.trigger = 'dream' AND r.created_at >= ?2
             ORDER BY r.created_at ASC",
        )?;
        let rows = stmt.query_map(params![agent_id, since], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)? != 0,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<i64>>(6)?.map(|d| d != 0),
            ))
        })?;
        for (bundle, path, seq, deleted, at, cycle_id, previous_deleted) in
            rows.filter_map(|r| r.ok())
        {
            let Some(at) = crate::time::from_millis_opt(at) else {
                continue;
            };
            // Classification follows the **bundle the change lives in**, not the table it was
            // written to. After the unification there is one place identity changes
            // are recorded, so the separate `core_revision` query that used to supply these
            // rows has nothing left to read and is gone: implementing FR-031 meant deleting a
            // query and adding a predicate, not adding a mechanism.
            let kind = revision_kind(&bundle, deleted, previous_deleted);
            out.push(DreamRevision {
                kind,
                bundle: Some(bundle),
                path: Some(path),
                seq,
                at,
                cycle_id,
            });
        }

        out.sort_by_key(|r| r.at);
        Ok(out)
    }
}
