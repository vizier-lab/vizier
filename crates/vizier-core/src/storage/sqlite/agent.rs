use crate::time::Timestamp;
use anyhow::{Context, Result, anyhow};

use std::collections::HashMap;

use crate::storage::sql::{OptionalExtension, SqlValue, params};
use crate::{
    schema::{
        AgentConfig, CoreRevision, CoreRevisionSummary, PaginatedCoreRevisions, RevisionDiff,
        RevisionOrigin, RevisionTrigger, RollbackResponse, Share, ShareGrant,
    },
    storage::{
        agent::{AgentStorage, AgentViewer},
        diff::diff_lines,
        sqlite::{
            SqlStorage,
            core_revision::{self, CoreRevisionRow},
            memory_revision, opt_text, text,
        },
    },
};

/// The rows of one agent that `delete_agent` used to leave behind: its conversations (history,
/// details, reactions, platform links, reply recordings), memory graph, passages and vectors,
/// tasks and their runs, dream journal, shares, and its keys in `state`. Each child row is
/// deleted explicitly, since the cascades only fire with `PRAGMA foreign_keys` on.
pub(crate) fn delete_agent_data(conn: &crate::storage::sql::Connection, agent_id: &str) -> Result<()> {
    let history = "SELECT uid FROM session_history WHERE agent_id = ?1";
    for child in ["message_reaction", "platform_message_link", "reply_audio"] {
        conn.execute(
            &format!("DELETE FROM {child} WHERE history_uid IN ({history})"),
            params![agent_id],
        )?;
    }
    for table in [
        "platform_message_link",
        "session_history",
        "session_detail",
        "task_run",
        "task",
        "dream_journal",
        "learning_progress",
        "learning_entry",
        "learning_change",
        "memory_passage",
        "memory_edge",
        "memory_node",
        "memory",
        "agent_share",
    ] {
        conn.execute(
            &format!("DELETE FROM {table} WHERE agent_id = ?1"),
            params![agent_id],
        )?;
    }
    // Its triggers and everything they recorded.
    for table in ["trigger_delivery", "trigger_triage_call", "trigger_monitor"] {
        conn.execute(
            &format!("DELETE FROM {table} WHERE trigger_id IN (SELECT id FROM agent_trigger WHERE agent_id = ?1)"),
            params![agent_id],
        )?;
    }
    for table in ["trigger_event", "trigger_run", "agent_trigger"] {
        conn.execute(&format!("DELETE FROM {table} WHERE agent_id = ?1"), params![agent_id])?;
    }
    conn.execute(
        "DELETE FROM shared_snapshot_audience WHERE share_id IN \
         (SELECT share_id FROM shared_snapshot WHERE agent_id = ?1)",
        params![agent_id],
    )?;
    conn.execute(
        "DELETE FROM shared_snapshot WHERE agent_id = ?1",
        params![agent_id],
    )?;

    // Its memory vectors, in every per-width table (`{agent}/{bundle}/{path}#{n}`).
    let vector_tables = match conn.backend() {
        crate::storage::sql::Backend::Sqlite => {
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND sql LIKE 'CREATE VIRTUAL TABLE%' \
             AND (name = 'document_index' OR name LIKE 'document!_index!_d%' ESCAPE '!')"
        }
        crate::storage::sql::Backend::Postgres => {
            "SELECT table_name FROM information_schema.tables \
             WHERE table_schema = current_schema() \
             AND table_name LIKE 'document!_index!_d%' ESCAPE '!'"
        }
    };
    let tables = conn
        .query_all(vector_tables, ())?
        .into_iter()
        .map(|row| row.get::<_, String>(0))
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    let prefix = format!("{agent_id}/");
    for table in tables {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE context = 'memory' AND substr(path, 1, {}) = ?1",
                prefix.chars().count()
            ),
            params![prefix],
        )?;
    }

    // Its keys in `state`: dream and learning bookkeeping, the memory index width, and the active topic of
    // each chat platform's channel (`{agent}__{discord|telegram|whatsapp}__{id}`, ids without `_`).
    for key in [
        format!("dream_last_time:{agent_id}"),
        format!("dream_status:{agent_id}"),
        format!("learning_since:{agent_id}"),
        format!("memory.index_dimension.{agent_id}"),
    ] {
        conn.execute("DELETE FROM state WHERE key = ?1", params![key])?;
    }
    for platform in ["discord", "telegram", "whatsapp"] {
        let prefix = format!("{agent_id}__{platform}__");
        let len = prefix.chars().count();
        conn.execute(
            &format!(
                "DELETE FROM state WHERE substr(key, 1, {len}) = ?1 \
                 AND substr(key, {}) NOT LIKE '%!_%' ESCAPE '!'",
                len + 1
            ),
            params![prefix],
        )?;
    }
    Ok(())
}

fn millis_to_datetime(ms: i64) -> Timestamp {
    crate::time::from_millis_opt(ms).unwrap_or_else(crate::time::now)
}

fn summary(row: &CoreRevisionRow, latest_seq: i64) -> CoreRevisionSummary {
    CoreRevisionSummary {
        seq: row.seq,
        actor: row.actor.clone(),
        trigger: row.trigger.clone(),
        created_at: millis_to_datetime(row.created_at),
        is_current: row.seq == latest_seq,
        size_bytes: row.content.len(),
    }
}

/// Every column of `agent_config` but `agent_id`. A config's other fields are its `settings`.
const CONFIG_COLUMNS: [&str; 7] =
    ["name", "description", "owner_id", "avatar_url", "provider", "model", "settings"];

/// The fields of a config that are stored outside `settings`.
const OUTSIDE_SETTINGS: [&str; 7] =
    ["name", "description", "owner_id", "avatar_url", "provider", "model", "shared_to"];

/// The values of [`CONFIG_COLUMNS`], for a config as it is to be stored (secrets already sealed).
fn config_values(config: &AgentConfig) -> Result<Vec<SqlValue>> {
    let mut settings = serde_json::to_value(config)?;
    let fields = settings.as_object_mut().context("an agent config is a JSON object")?;
    for field in OUTSIDE_SETTINGS {
        fields.remove(field);
    }
    Ok(vec![
        text(&config.name),
        opt_text(config.description.as_ref()),
        opt_text(config.owner_id.as_ref()),
        opt_text(config.avatar_url.as_ref()),
        text(config.provider.to_string()),
        text(&config.model),
        text(serde_json::to_string(&settings)?),
    ])
}

/// `agent_id` first, then [`config_values`], numbered in that order.
fn config_params(agent_id: &str, config: &AgentConfig) -> Result<Vec<SqlValue>> {
    let mut values = vec![text(agent_id)];
    values.extend(config_values(config)?);
    Ok(values)
}

pub(crate) fn insert_row(
    conn: &crate::storage::sql::Connection,
    table: &str,
    agent_id: &str,
    config: &AgentConfig,
) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO {table} (agent_id, {}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            CONFIG_COLUMNS.join(", ")
        ),
        config_params(agent_id, config)?,
    )?;
    Ok(())
}

/// Who an agent is shared with, in order, one row per grant. A share always includes Chat; a
/// person listed twice counts once, as their first entry decides access.
pub(crate) fn insert_shares(
    conn: &crate::storage::sql::Connection,
    agent_id: &str,
    shared_to: &[Share],
) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for (position, share) in shared_to.iter().enumerate() {
        if !seen.insert(&share.user_id) {
            continue;
        }
        let mut grants = share.grants.clone();
        grants.insert(ShareGrant::Chat);
        for grant in grants.iter().map(|g| g.as_str()) {
            conn.execute(
                "INSERT INTO agent_share (agent_id, user_id, grant_name, position) VALUES (?1, ?2, ?3, ?4)",
                params![agent_id, share.user_id, grant, position as i64],
            )?;
        }
    }
    Ok(())
}

/// The shares of the agents `filter` finds, by agent, in the order they were saved.
fn load_shares(
    conn: &crate::storage::sql::Connection,
    filter: &str,
    args: Vec<SqlValue>,
) -> Result<HashMap<String, Vec<Share>>> {
    let sql = format!(
        "SELECT agent_id, user_id, grant_name FROM agent_share {filter} ORDER BY agent_id, position"
    );
    let mut shares: HashMap<String, Vec<Share>> = HashMap::new();
    for row in conn.query_all(&sql, args)? {
        let (agent_id, user_id, grant): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let of_agent = shares.entry(agent_id).or_default();
        if of_agent.last().is_none_or(|share| share.user_id != user_id) {
            of_agent.push(Share { user_id, grants: Default::default() });
        }
        if let (Some(share), Ok(grant)) = (of_agent.last_mut(), grant.parse()) {
            share.grants.insert(grant);
        }
    }
    Ok(shares)
}

/// The stored configs `filter` finds, secrets still sealed. A row that no longer reads is left
/// out.
fn load_configs(
    conn: &crate::storage::sql::Connection,
    filter: &str,
    args: Vec<SqlValue>,
) -> Result<Vec<(String, AgentConfig)>> {
    let sql = format!("SELECT agent_id, {} FROM agent_config {filter}", CONFIG_COLUMNS.join(", "));
    let mut out = Vec::new();
    for row in conn.query_all(&sql, args)? {
        let read = || -> Result<(String, AgentConfig)> {
            let mut settings: serde_json::Value = serde_json::from_str(&row.get::<_, String>(7)?)?;
            let fields = settings.as_object_mut().context("stored settings are not a JSON object")?;
            for (column, name) in CONFIG_COLUMNS.iter().take(6).enumerate() {
                if let Some(value) = row.get::<_, Option<String>>(column + 1)? {
                    fields.insert(name.to_string(), value.into());
                }
            }
            Ok((row.get(0)?, serde_json::from_value(settings)?))
        };
        if let Ok(agent) = read() {
            out.push(agent);
        }
    }
    Ok(out)
}

impl SqlStorage {
    /// The configs of the agents `filter` (on `agent_config`) finds, with their shares and their
    /// secrets opened.
    fn agents_where(&self, filter: &str, args: Vec<SqlValue>) -> Result<Vec<(String, AgentConfig)>> {
        let (configs, mut shares) = {
            let conn = self.conn.lock()?;
            let shared = format!("WHERE agent_id IN (SELECT agent_id FROM agent_config {filter})");
            (load_configs(&conn, filter, args.clone())?, load_shares(&conn, &shared, args)?)
        };
        configs
            .into_iter()
            .map(|(agent_id, mut config)| {
                config.shared_to = shares.remove(&agent_id).unwrap_or_default();
                let config =
                    crate::encryption::fields::decrypt_agent_config(&self.cipher, &agent_id, &config)
                        .with_context(|| format!("agent '{agent_id}'"))?;
                Ok((agent_id, config))
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl AgentStorage for SqlStorage {
    async fn list_agents(&self) -> Result<Vec<(String, AgentConfig)>> {
        self.agents_where("", vec![])
    }

    async fn agents_visible_to(&self, user_id: &str, all: bool) -> Result<Vec<(String, AgentConfig)>> {
        if all {
            return self.agents_where("", vec![]);
        }
        self.agents_where(
            "WHERE owner_id = ?1 OR agent_id IN (SELECT agent_id FROM agent_share WHERE user_id = ?1)",
            vec![text(user_id)],
        )
    }

    async fn agents_in_common(&self, a: &AgentViewer, b: &AgentViewer) -> Result<Vec<(String, String)>> {
        let mut args: Vec<SqlValue> = vec![];
        let mut limits: Vec<String> = vec![];
        for person in [a, b] {
            if person.all {
                continue;
            }
            args.push(text(&person.user_id));
            let n = args.len();
            limits.push(format!(
                "(owner_id = ?{n} OR agent_id IN \
                 (SELECT agent_id FROM agent_share WHERE user_id = ?{n} AND grant_name = 'chat'))"
            ));
        }
        let filter = if limits.is_empty() { String::new() } else { format!("WHERE {}", limits.join(" AND ")) };
        let conn = self.conn.lock()?;
        conn.query_all(&format!("SELECT agent_id, name FROM agent_config {filter}"), args)?
            .iter()
            .map(|row| Ok((row.get(0)?, row.get(1)?)))
            .collect()
    }

    async fn get_agent(&self, agent_id: &str) -> Result<Option<AgentConfig>> {
        Ok(self
            .agents_where("WHERE agent_id = ?1", vec![text(agent_id)])?
            .pop()
            .map(|(_, config)| config))
    }

    async fn create_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        let (protected, _) = crate::encryption::fields::protect_agent_config(
            &self.cipher,
            agent_id,
            config,
            crate::encryption::ProtectMode::Write,
        )?;
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        insert_row(&tx, "agent_config", agent_id, &protected)?;
        insert_shares(&tx, agent_id, &protected.shared_to)?;
        tx.commit()?;
        Ok(())
    }

    async fn update_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        let (protected, _) = crate::encryption::fields::protect_agent_config(
            &self.cipher,
            agent_id,
            config,
            crate::encryption::ProtectMode::Write,
        )?;
        let sets = CONFIG_COLUMNS
            .iter()
            .enumerate()
            .map(|(i, column)| format!("{column} = ?{}", i + 2))
            .collect::<Vec<_>>()
            .join(", ");
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        let updated = tx.execute(
            &format!("UPDATE agent_config SET {sets} WHERE agent_id = ?1"),
            config_params(agent_id, &protected)?,
        )?;
        if updated == 0 {
            return Err(anyhow::anyhow!("Agent '{}' not found", agent_id));
        }
        tx.execute("DELETE FROM agent_share WHERE agent_id = ?1", params![agent_id])?;
        insert_shares(&tx, agent_id, &protected.shared_to)?;
        tx.commit()?;
        Ok(())
    }

    async fn delete_agent(&self, agent_id: &str) -> Result<()> {
        self.remove_agent_rows(agent_id, true)
    }

    async fn purge_agent(&self, agent_id: &str) -> Result<()> {
        self.remove_agent_rows(agent_id, false)
    }

    /// **Deprecated**: identity is the memory
    /// document `core/soul`. This answers from the legacy sources only, for the spawn-time
    /// seed and for the removal tracked in issue #82.
    async fn get_agent_core(&self, agent_id: &str) -> Result<Option<String>> {
        if let Some(content) = self.read_agent_core(agent_id)? {
            return Ok(Some(content));
        }
        // Legacy location: before `agent_core` was wired up, CORE lived inside the agent config
        // JSON. `VizierDependencies::migrate_agent_cores` moves it over on startup; reading it
        // here keeps a not-yet-migrated deployment intact in the meantime.
        Ok(self.get_agent(agent_id).await?.and_then(|c| c.core))
    }

    /// **Deprecated**. Kept for the filesystem
    /// migration, which still carries a legacy CORE into the legacy table; nothing else writes
    /// it. Identity saves go through `write_memory` at `core/soul`.
    ///
    /// Upserts the CORE and appends a `core_revision` entry in one transaction, so a save and
    /// its history entry either both land or neither does.
    async fn set_agent_core(
        &self,
        agent_id: &str,
        core: &str,
        origin: &RevisionOrigin,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        let current: Option<String> = tx
            .query_row(
                "SELECT content FROM agent_core WHERE agent_id = ?1",
                params![agent_id],
                |row| row.get(0),
            )
            .optional()?;
        tx.execute(
            "INSERT INTO agent_core (agent_id, content) VALUES (?1, ?2)
             ON CONFLICT(agent_id) DO UPDATE SET content = excluded.content",
            params![agent_id, core],
        )?;
        core_revision::record(&tx, agent_id, core, origin, current.as_deref())?;
        tx.commit()?;
        Ok(())
    }

    async fn list_core_revisions(
        &self,
        agent_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<PaginatedCoreRevisions> {
        let conn = self.conn.lock()?;
        // A CORE that pre-dates history gets its baseline on first listing, so the
        // list is never empty for an agent that has a CORE.
        let current: Option<String> = conn
            .query_row(
                "SELECT content FROM agent_core WHERE agent_id = ?1",
                params![agent_id],
                |row| row.get(0),
            )
            .optional()?;
        core_revision::ensure_baseline(&conn, agent_id, current.as_deref())?;

        let latest_seq = core_revision::latest(&conn, agent_id)?
            .map(|r| r.seq)
            .unwrap_or(0);
        let (rows, total) = core_revision::list(&conn, agent_id, offset, limit)?;
        Ok(PaginatedCoreRevisions {
            revisions: rows.iter().map(|r| summary(r, latest_seq)).collect(),
            total,
            offset,
            limit: limit.clamp(1, core_revision::MAX_LIMIT),
        })
    }

    async fn get_core_revision(&self, agent_id: &str, seq: i64) -> Result<Option<CoreRevision>> {
        let conn = self.conn.lock()?;
        let Some(row) = core_revision::get(&conn, agent_id, seq)? else {
            return Ok(None);
        };
        let latest_seq = core_revision::latest(&conn, agent_id)?
            .map(|r| r.seq)
            .unwrap_or(0);
        let s = summary(&row, latest_seq);
        Ok(Some(CoreRevision {
            seq: s.seq,
            actor: s.actor,
            trigger: s.trigger,
            created_at: s.created_at,
            is_current: s.is_current,
            size_bytes: s.size_bytes,
            content: row.content,
        }))
    }

    async fn diff_core_revisions(
        &self,
        agent_id: &str,
        from: Option<i64>,
        to: i64,
    ) -> Result<RevisionDiff> {
        let conn = self.conn.lock()?;
        let to_row = core_revision::get(&conn, agent_id, to)?
            .ok_or_else(|| anyhow!("unknown version {to}"))?;
        let from_seq = from.unwrap_or(to - 1);
        // Diffing seq 1 "against its previous" means against nothing.
        let from_content = if from_seq < 1 {
            String::new()
        } else {
            core_revision::get(&conn, agent_id, from_seq)?
                .ok_or_else(|| anyhow!("unknown version {from_seq}"))?
                .content
        };
        let (hunks, additions, deletions) = diff_lines(&from_content, &to_row.content);
        Ok(RevisionDiff {
            from_seq: from_seq.max(0),
            to_seq: to,
            additions,
            deletions,
            hunks,
        })
    }

    async fn rollback_core(
        &self,
        agent_id: &str,
        seq: i64,
        origin: &RevisionOrigin,
    ) -> Result<RollbackResponse> {
        let (target, before) = {
            let conn = self.conn.lock()?;
            let target = core_revision::get(&conn, agent_id, seq)?
                .ok_or_else(|| anyhow!("unknown version {seq}"))?;
            let before = core_revision::latest(&conn, agent_id)?.map(|r| r.seq);
            (target, before)
        };
        // A rollback is just a save with rollback provenance — never a history rewrite.
        let origin = origin
            .clone()
            .with_trigger(RevisionTrigger::Rollback { restored_from: seq });
        self.set_agent_core(agent_id, &target.content, &origin)
            .await?;
        let after = {
            let conn = self.conn.lock()?;
            core_revision::latest(&conn, agent_id)?.map(|r| r.seq)
        };
        let no_change = after == before;
        Ok(RollbackResponse {
            no_change,
            new_seq: if no_change { None } else { after },
            restored_from: seq,
        })
    }
}

impl SqlStorage {
    fn read_agent_core(&self, agent_id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock()?;
        Ok(conn
            .query_row(
                "SELECT content FROM agent_core WHERE agent_id = ?1",
                params![agent_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?)
    }
}

#[cfg(test)]
mod encryption_tests {
    use serde_json::json;

    use super::*;
    use crate::encryption::storage_tests::{agent_config, file_backed, raw_value};

    /// Shell env values are protected at rest; model, prompt, shell path and `core` stay
    /// readable, and a tampered row fails instead of disappearing from the list.
    #[tokio::test]
    async fn shell_env_is_protected_but_the_rest_of_the_config_is_readable() {
        let h = file_backed();
        let s = &h.storage;
        s.create_agent(
            "dp-env",
            &agent_config(json!({"SHELL_TOKEN": "shell-secret-abc123"})),
        )
        .await
        .unwrap();

        let raw = raw_value(
            s,
            "SELECT settings FROM agent_config WHERE agent_id = 'dp-env'",
            &[],
        );
        assert!(raw.contains("enc:v1:"), "{raw}");
        assert!(!raw.contains("shell-secret-abc123"));
        assert_eq!(raw_value(s, "SELECT model FROM agent_config WHERE agent_id = 'dp-env'", &[]), "dummyplug");
        assert!(raw.contains("\"system_prompt\":\"be helpful\""));
        assert!(raw.contains("/bin/sh"));
        assert!(raw.contains("\"core\":\"core survives\""));

        let config = s.get_agent("dp-env").await.unwrap().unwrap();
        assert_eq!(config.core.as_deref(), Some("core survives"));

        s.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE agent_config SET settings = replace(settings, 'enc:v1:', 'enc:v1:x')",
                [],
            )
            .unwrap();
        assert!(s.get_agent("dp-env").await.is_err());
        assert!(s.list_agents().await.is_err());
    }

    /// Re-serializing the current `AgentConfig` drops the pre-016 moved keys, so their dead
    /// credentials cannot survive a save.
    #[tokio::test]
    async fn saving_an_agent_drops_legacy_credential_keys() {
        let h = file_backed();
        let s = &h.storage;
        let mut config = agent_config(json!({"SHELL_TOKEN": "shell-secret-abc123"}));
        config.core = Some("core".into());
        s.create_agent("dp-env", &config).await.unwrap();

        let raw = {
            let conn = s.conn.lock().unwrap();
            conn.query_row(
                "SELECT settings FROM agent_config WHERE agent_id = 'dp-env'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
        };
        assert!(!raw.contains("discord_token"));
        assert!(!raw.contains("telegram_token"));
        assert!(!raw.contains("mcp_servers"));
    }

    crate::postgres_tests!(
        shell_env_is_protected_but_the_rest_of_the_config_is_readable,
        saving_an_agent_drops_legacy_credential_keys,
    );
}

#[cfg(test)]
mod delete_tests {
    use super::*;
    use crate::storage::sql::SqlStore;

    fn storage() -> SqlStorage {
        // Auto-loaded into connections opened after this, for the memory vector tables.
        SqlStorage::register_sqlite_vec();
        let store = SqlStore::sqlite_in_memory().unwrap();
        store
            .lock()
            .unwrap()
            .with_rusqlite(|c| {
                c.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
                SqlStorage::init_schema(c).unwrap();
            })
            .unwrap();
        SqlStorage::new(store)
    }

    fn agent() -> AgentConfig {
        serde_json::from_value(serde_json::json!({
            "name": "A",
            "provider": "dummyplug",
            "model": "dummyplug",
            "thinking_depth": 1,
            "tools": { "timeout": "30s" },
            "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "30s",
            "heartbeat_interval": "60s",
        }))
        .unwrap()
    }

    /// Rows of every kind `delete_agent` once left behind, for `agent`.
    fn seed(s: &SqlStorage, agent: &str) {
        let conn = s.conn.lock().unwrap();
        let uid = format!("{agent}-h1");
        let run = [
            format!("INSERT INTO session_history (uid, agent_id, channel, topic, timestamp, content_type, data) VALUES ('{uid}', '{agent}', 'http__u__c', 't', 1, 'request', '{{}}')"),
            format!("INSERT INTO message_reaction (history_uid, reactor_id, emoji, added_at) VALUES ('{uid}', 'p', 'x', 1)"),
            format!("INSERT INTO platform_message_link (agent_id, platform, chat_id, message_id, history_uid) VALUES ('{agent}', 'discord', '1', '2', '{uid}')"),
            format!("INSERT INTO session_detail (id, agent_id, channel, channel_json, topic, title) VALUES ('{agent}-d', '{agent}', 'http__u__c', '{{}}', 't', 'T')"),
            format!("INSERT INTO task (id, agent_id, slug, is_active, title, instruction, schedule_kind, requester_kind, requester_id, created_at) VALUES ('{agent}-t', '{agent}', 's', 1, 'T', 'do', 'cron', 'user', 'u', '')"),
            format!("INSERT INTO task_run (agent_id, task_slug, ran_at, session_key, state) VALUES ('{agent}', 's', 1, 'k', 'answered')"),
            format!("INSERT INTO dream_journal (id, agent_id, stage, timestamp, data) VALUES ('{agent}-j', '{agent}', 'x', 1, '{{}}')"),
            format!("INSERT INTO memory_node (agent_id, bundle, path, slug, title, tags_json, created_at, updated_at) VALUES ('{agent}', 'b', 'p', 'p', 'P', '[]', '', '')"),
            format!("INSERT INTO state (key, value) VALUES ('dream_status:{agent}', '\"Idle\"')"),
            format!("INSERT INTO state (key, value) VALUES ('{agent}__discord__42', '{{}}')"),
            format!("INSERT INTO state (key, value) VALUES ('learning_since:{agent}', '0')"),
            format!("INSERT INTO state (key, value) VALUES ('agent.{agent}.lent_tools', '[]')"),
            format!("INSERT INTO learning_progress (agent_id, channel, session) VALUES ('{agent}', 'c', '{{}}')"),
            format!("INSERT INTO learning_entry (id, agent_id, session, learned, noticed, created_at) VALUES ('{agent}-e', '{agent}', '{{}}', '[]', '[]', 1)"),
            format!("INSERT INTO learning_change (reflection_id, agent_id, kind, action, name, at) VALUES ('{agent}-e', '{agent}', 'memory', 'created', 'n', 1)"),
        ];
        for sql in run {
            conn.execute(&sql, ()).unwrap();
        }
    }

    fn count(s: &SqlStorage, sql: &str) -> i64 {
        let conn = s.conn.lock().unwrap();
        conn.query_row(sql, (), |row| row.get(0)).unwrap()
    }

    #[tokio::test]
    async fn deleting_an_agent_deletes_its_conversations_and_everything_else() {
        let s = storage();
        s.create_agent("a", &agent()).await.unwrap();
        s.create_agent("a__discord", &agent()).await.unwrap();
        s.create_agent("b", &agent()).await.unwrap();
        seed(&s, "a");
        seed(&s, "b");
        // Another agent's channel state whose key starts like one of `a`'s.
        s.conn
            .lock()
            .unwrap()
            .execute("INSERT INTO state (key, value) VALUES ('a__discord__discord__7', '{}')", ())
            .unwrap();

        {
            let conn = s.conn.lock().unwrap();
            conn.execute_batch(
                "CREATE VIRTUAL TABLE document_index USING vec0(embedding float[2], context TEXT, path TEXT);
                 CREATE VIRTUAL TABLE document_index_d3 USING vec0(embedding float[3], context TEXT, path TEXT);",
            )
            .unwrap();
            for (table, dim, path) in [
                ("document_index", 2, "a/b/p#0"),
                ("document_index", 2, "b/b/p#0"),
                ("document_index_d3", 3, "a/b/q#0"),
                ("document_index_d3", 3, "a__discord/b/q#0"),
            ] {
                let v = format!("[{}]", vec!["0.5"; dim].join(","));
                conn.execute(
                    &format!("INSERT INTO {table} (embedding, context, path) VALUES (?1, 'memory', ?2)"),
                    params![v, path],
                )
                .unwrap();
            }
        }

        s.delete_agent("a").await.unwrap();

        assert_eq!(count(&s, "SELECT COUNT(*) FROM document_index WHERE path LIKE 'a/%'"), 0);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM document_index_d3 WHERE path LIKE 'a/%'"), 0);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM document_index"), 1);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM document_index_d3"), 1);

        for table in [
            "session_history",
            "session_detail",
            "platform_message_link",
            "task",
            "task_run",
            "dream_journal",
            "memory_node",
            "learning_progress",
            "learning_entry",
            "learning_change",
        ] {
            assert_eq!(
                count(&s, &format!("SELECT COUNT(*) FROM {table} WHERE agent_id = 'a'")),
                0,
                "{table} outlived its agent"
            );
            assert_eq!(
                count(&s, &format!("SELECT COUNT(*) FROM {table} WHERE agent_id = 'b'")),
                1,
                "{table} of another agent was touched"
            );
        }
        assert_eq!(count(&s, "SELECT COUNT(*) FROM message_reaction"), 1);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key = 'learning_since:a'"), 0);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key = 'learning_since:b'"), 1);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key = 'agent.a.lent_tools'"), 0);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key = 'agent.b.lent_tools'"), 1);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key IN ('dream_status:a', 'a__discord__42')"), 0);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM state WHERE key IN ('dream_status:b', 'b__discord__42', 'a__discord__discord__7')"), 3);
    }

    #[tokio::test]
    async fn deleting_an_unknown_agent_deletes_nothing() {
        let s = storage();
        seed(&s, "ghost");
        assert!(s.delete_agent("ghost").await.is_err());
        assert_eq!(count(&s, "SELECT COUNT(*) FROM session_history WHERE agent_id = 'ghost'"), 1);
    }
}

impl SqlStorage {
    /// Every row of `agent_id`, in one transaction. With `require_row`, an agent with no config
    /// row is refused and nothing is removed; without it, what an import staged for an agent
    /// that was never created goes too.
    fn remove_agent_rows(&self, agent_id: &str, require_row: bool) -> Result<()> {
        let guard = self.conn.lock()?;
        // One transaction: an agent is deleted whole or not at all, never half.
        let conn = guard.unchecked_transaction()?;
        // Its conversations, memory, tasks, dreams, shares and per-agent state. These used to be
        // left behind, so a deleted agent's history outlived it (and came back with a re-created
        // agent of the same id).
        delete_agent_data(&conn, agent_id)?;
        conn.execute(
            "DELETE FROM agent_core WHERE agent_id = ?1",
            params![agent_id],
        )?;
        // History dies with the agent: both revision tables are keyed by agent_id.
        core_revision::delete_agent(&conn, agent_id)?;
        memory_revision::delete_agent(&conn, agent_id)?;
        // Usage dies with the agent, and only with it.
        super::usage::delete_agent(&conn, agent_id)?;
        // Its bots go with it, and its attachments to shared integrations
        // (`IntegrationStorage::delete_agent_integrations`), on the connection already held.
        super::integration::delete_agent_integrations(&conn, agent_id)?;
        // What it asked the people it talked to.
        super::question::delete_agent(&conn, agent_id)?;
        conn.execute(
            "DELETE FROM client_tool_call WHERE agent_id = ?1",
            params![agent_id],
        )?;
        conn.execute(
            "DELETE FROM scratch_file WHERE agent_id = ?1",
            params![agent_id],
        )?;
        // Its detached scripts; their tasks were stopped with the instance.
        conn.execute(
            "DELETE FROM detached_script WHERE agent_id = ?1",
            params![agent_id],
        )?;
        // Secret values and their change log never outlive their agent.
        super::secret::delete_agent_secrets(&conn, agent_id)?;
        // Its interactive pages and their versions; the blobs go by prefix.
        super::ui_page::delete_agent_pages(&conn, agent_id)?;
        // Its custom tools, versions, categories and their log.
        super::delete_agent_custom_tools(&conn, agent_id)?;
        // Its notifications go with it; their read rows cascade.
        super::notification::delete_agent_notifications(&conn, agent_id)?;
        // The apps it drives stay, with no driver.
        conn.execute(
            "DELETE FROM session_turn WHERE agent_id = ?1",
            params![agent_id],
        )?;
        // Its ownership fence: a re-created agent of the same id starts a new scope,
        // so this process also forgets the fence it held, which no row would match any more.
        conn.execute(
            "DELETE FROM owner_fence WHERE scope = ?1",
            params![format!("agent:{agent_id}")],
        )?;
        // Its Telegram side-chat deletion ledger: message ids only, but still its own.
        conn.execute(
            "DELETE FROM state WHERE key = ?1",
            params![format!("side_chat_pending__{agent_id}")],
        )?;
        // The names of the tools clients lent it.
        conn.execute(
            "DELETE FROM state WHERE key = ?1",
            params![crate::custom_tools::lent::key(agent_id)],
        )?;
        // Its transient session-file records and permanent artifact metadata go with it;
        // blobs and content files are removed after the commit by
        // `SessionFiles` and `Artifacts`.
        conn.execute(
            "DELETE FROM session_file WHERE agent_id = ?1",
            params![agent_id],
        )?;
        // Another agent created with this id must not inherit its conversations' files.
        conn.execute("DELETE FROM upload_link WHERE agent_id = ?1", params![agent_id])?;
        conn.execute(
            "DELETE FROM artifact_reference WHERE agent_id = ?1",
            params![agent_id],
        )?;
        conn.execute(
            "DELETE FROM artifact_event WHERE agent_id = ?1",
            params![agent_id],
        )?;
        conn.execute(
            "DELETE FROM artifact WHERE agent_id = ?1",
            params![agent_id],
        )?;
        let deleted = conn.execute(
            "DELETE FROM agent_config WHERE agent_id = ?1",
            params![agent_id],
        )?;
        if deleted == 0 && require_row {
            // Dropping the transaction rolls every statement above back.
            return Err(anyhow::anyhow!("Agent '{}' not found", agent_id));
        }
        conn.commit()?;
        self.fences
            .forget(&crate::storage::fence::Scope::Agent(agent_id.to_owned()));
        Ok(())
    }
}
