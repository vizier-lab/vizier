use std::collections::HashMap;

use anyhow::{Result, anyhow};

use crate::{
    encryption::{
        IntegrationSecretPaths, ProtectMode, SecretCipher,
        fields::{decrypt_integration_settings, protect_integration_settings},
    },
    schema::{
        AgentId, EventAction, EventDraft, GlobalServer, InstallAction, InstallEvent, InstallEventDraft,
        InstallSubject, IntegrationFamily, KindOff, MCP_KIND, Requester, policy::PolicySubject,
    },
    storage::{
        install_integration::InstallIntegrationStorage,
        integration::IntegrationConflict,
        sql::{Connection, OptionalExtension, params},
        sqlite::{
            SqlStorage,
            connection_policy::{check_not_required, check_rename_of_required, delete_policy},
            integration::{check_mcp_name, parse_time, record},
        },
    },
};

/// Held by every write that changes what agents may use or which names they hold, so the
/// revision grows in commit order and two names cannot be taken at once.
pub(super) const LOCK: &str = "install_integrations";

const SERVER_TABLE: &str = "global_mcp_server";

/// Global servers matching `filter` (a SQL condition over `global_mcp_server`), by name, with
/// the agents connected to them.
fn load(
    conn: &Connection,
    cipher: &SecretCipher,
    paths: &dyn IntegrationSecretPaths,
    filter: &str,
    params: &[&dyn crate::storage::sql::ToSql],
) -> Result<Vec<GlobalServer>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, name, description, settings, enabled, created_by, created_at, updated_at \
         FROM global_mcp_server WHERE {filter} ORDER BY name"
    ))?;
    let rows = stmt
        .query_map(params, |row| {
            let created_at: String = row.get(6)?;
            let updated_at: String = row.get(7)?;
            let settings: String = row.get(3)?;
            Ok((
                GlobalServer {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    settings: serde_json::Value::Null,
                    enabled: row.get::<_, i64>(4)? != 0,
                    agents: vec![],
                    created_by: row.get(5)?,
                    created_at: parse_time(&created_at),
                    updated_at: parse_time(&updated_at),
                },
                settings,
            ))
        })?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    drop(stmt);

    let mut agents: HashMap<String, Vec<AgentId>> = HashMap::new();
    let mut stmt = conn.prepare("SELECT server_id, agent_id FROM global_mcp_connection ORDER BY created_at, agent_id")?;
    for row in stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))? {
        let (server, agent) = row?;
        agents.entry(server).or_default().push(agent);
    }

    rows.into_iter()
        .map(|(mut server, settings)| {
            // The parse error may quote the row, which holds secrets.
            let settings = serde_json::from_str(&settings)
                .map_err(|_| anyhow!("global MCP server '{}' has unreadable settings", server.id))?;
            server.settings = decrypt_integration_settings(cipher, SERVER_TABLE, paths, &server.id, MCP_KIND, &settings)
                .map_err(|e| anyhow!("global MCP server '{}': {e}", server.id))?;
            server.agents = agents.remove(&server.id).unwrap_or_default();
            Ok(server)
        })
        .collect()
}

fn get(conn: &Connection, cipher: &SecretCipher, paths: &dyn IntegrationSecretPaths, id: &str) -> Result<Option<GlobalServer>> {
    Ok(load(conn, cipher, paths, "id = ?1", &[&id])?.into_iter().next())
}

pub(super) fn record_install(
    conn: &Connection,
    subject: InstallSubject,
    subject_id: &str,
    subject_name: &str,
    event: &InstallEventDraft,
) -> Result<()> {
    let seq = conn.dialect().next_sequence_value("install_integration_event", "seq");
    conn.execute(
        &format!(
            "INSERT INTO install_integration_event (seq, subject, subject_id, subject_name, actor, action, fields, at) \
             VALUES ({seq}, ?1, ?2, ?3, ?4, ?5, ?6, ?7)"
        ),
        params![
            subject.as_str(),
            subject_id,
            subject_name,
            event.actor,
            event.action.as_str(),
            serde_json::to_string(&event.fields)?,
            crate::time::stored_now(),
        ],
    )?;
    Ok(())
}

#[async_trait::async_trait]
impl InstallIntegrationStorage for SqlStorage {
    async fn install_revision(&self) -> Result<i64> {
        Ok(self
            .conn
            .lock()?
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM install_integration_event", [], |row| row.get(0))?)
    }

    async fn list_kinds_off(&self) -> Result<Vec<KindOff>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT kind, turned_off_by, turned_off_at FROM integration_kind_off ORDER BY kind")?;
        let kinds = stmt
            .query_map([], |row| {
                let at: String = row.get(2)?;
                Ok(KindOff { kind: row.get(0)?, turned_off_by: row.get(1)?, turned_off_at: parse_time(&at) })
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        Ok(kinds)
    }

    async fn set_kind_on(&self, kind: &str, name: &str, on: bool, by: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        if !on {
            check_not_required(&tx, &PolicySubject::addon(kind), name)?;
        }
        let changed = if on {
            tx.execute("DELETE FROM integration_kind_off WHERE kind = ?1", [kind])?
        } else {
            tx.execute(
                "INSERT INTO integration_kind_off (kind, turned_off_by, turned_off_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT DO NOTHING",
                params![kind, by, crate::time::stored_now()],
            )?
        } > 0;
        if changed {
            let action = if on { InstallAction::TurnedOn } else { InstallAction::TurnedOff };
            record_install(&tx, InstallSubject::Kind, kind, name, &InstallEventDraft::new(by, action))?;
        }
        tx.commit()?;
        Ok(changed)
    }

    async fn list_global_servers(&self) -> Result<Vec<GlobalServer>> {
        load(&self.conn.lock()?, &self.cipher, &*self.secret_paths, "1 = 1", &[])
    }

    async fn get_global_server(&self, id: &str) -> Result<Option<GlobalServer>> {
        get(&self.conn.lock()?, &self.cipher, &*self.secret_paths, id)
    }

    async fn save_global_server(&self, server: &GlobalServer, events: &[InstallEventDraft]) -> Result<Vec<AgentId>> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;

        let same_name = tx
            .query_row(
                "SELECT id FROM global_mcp_server WHERE name = ?1 AND id != ?2",
                params![server.name, server.id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if let Some(server_id) = same_name {
            return Err(IntegrationConflict::NameInUse { server_id, name: server.name.clone() }.into());
        }
        let count: i64 = tx.query_row(
            "SELECT COUNT(DISTINCT c.agent_id) FROM global_mcp_connection c \
             JOIN integration_attachment a ON a.agent_id = c.agent_id \
             JOIN integration i ON i.id = a.integration_id \
             WHERE c.server_id = ?1 AND i.family = 'mcp' AND i.name = ?2",
            params![server.id, server.name],
            |row| row.get(0),
        )?;
        if count > 0 {
            return Err(IntegrationConflict::NameInUseOnAgents { count: count as usize, name: server.name.clone() }.into());
        }

        check_rename_of_required(&tx, &server.id, &server.name)?;
        if !server.enabled {
            check_not_required(&tx, &PolicySubject::server(&server.id), &server.name)?;
        }

        let (settings, _) = protect_integration_settings(
            &self.cipher,
            SERVER_TABLE,
            &*self.secret_paths,
            &server.id,
            MCP_KIND,
            &server.settings,
            ProtectMode::Write,
        )?;
        tx.execute(
            "INSERT INTO global_mcp_server (id, name, description, settings, enabled, created_by, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, description = excluded.description, \
             settings = excluded.settings, enabled = excluded.enabled, updated_at = excluded.updated_at",
            params![
                server.id,
                server.name,
                server.description,
                serde_json::to_string(&settings)?,
                server.enabled as i64,
                server.created_by,
                crate::time::stored(server.created_at),
                crate::time::stored(server.updated_at),
            ],
        )?;
        for event in events {
            record_install(&tx, InstallSubject::Server, &server.id, &server.name, event)?;
        }
        let agents = get(&tx, &self.cipher, &*self.secret_paths, &server.id)?.map(|s| s.agents).unwrap_or_default();
        tx.commit()?;
        Ok(agents)
    }

    async fn delete_global_server(&self, id: &str, by: &str) -> Result<Vec<AgentId>> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let Some((name, agents)) = server_name_and_agents(&tx, id)? else {
            return Ok(vec![]);
        };
        let policy = PolicySubject::server(id);
        check_not_required(&tx, &policy, &name)?;
        delete_policy(&tx, &policy)?;
        let event = EventDraft::new(Requester::User(by.to_string()), EventAction::Disconnected);
        record(&tx, &agents, Some(id), &name, IntegrationFamily::Mcp, &event)?;
        tx.execute("DELETE FROM global_mcp_connection WHERE server_id = ?1", [id])?;
        tx.execute("DELETE FROM global_mcp_server WHERE id = ?1", [id])?;
        record_install(&tx, InstallSubject::Server, id, &name, &InstallEventDraft::new(by, InstallAction::Deleted))?;
        tx.commit()?;
        Ok(agents)
    }

    async fn connected_servers(&self, agent_id: &str) -> Result<Vec<GlobalServer>> {
        load(
            &self.conn.lock()?,
            &self.cipher,
            &*self.secret_paths,
            "id IN (SELECT server_id FROM global_mcp_connection WHERE agent_id = ?1)",
            &[&agent_id],
        )
    }

    async fn set_connection(&self, server_id: &str, agent_id: &str, on: bool, draft: &EventDraft) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let Some((name, agents)) = server_name_and_agents(&tx, server_id)? else {
            return Err(anyhow!("global MCP server '{server_id}' not found"));
        };
        if on == agents.iter().any(|a| a == agent_id) {
            return Ok(false);
        }
        if on {
            check_mcp_name(&tx, server_id, &name, agent_id)?;
            tx.execute(
                "INSERT INTO global_mcp_connection (server_id, agent_id, connected_by, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![server_id, agent_id, serde_json::to_string(&draft.actor)?, crate::time::stored_now()],
            )?;
        } else {
            tx.execute(
                "DELETE FROM global_mcp_connection WHERE server_id = ?1 AND agent_id = ?2",
                params![server_id, agent_id],
            )?;
        }
        record(&tx, &[agent_id.to_string()], Some(server_id), &name, IntegrationFamily::Mcp, draft)?;
        tx.commit()?;
        Ok(true)
    }

    async fn list_install_events(&self, before: Option<i64>, limit: usize) -> Result<Vec<InstallEvent>> {
        list_events(&self.conn.lock()?, "subject != 'secret'", before, limit)
    }
}

/// Recorded changes matching `filter` (a SQL condition), newest first.
pub(super) fn list_events(conn: &Connection, filter: &str, before: Option<i64>, limit: usize) -> Result<Vec<InstallEvent>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT seq, subject, subject_id, subject_name, actor, action, fields, at FROM install_integration_event \
         WHERE (CAST(?1 AS BIGINT) IS NULL OR seq < ?1) AND {filter} ORDER BY seq DESC LIMIT ?2"
    ))?;
    let events = stmt
        .query_map(params![before, limit as i64], event_from_row)?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    Ok(events.into_iter().flatten().collect())
}

/// Without its settings, so a server whose secrets cannot be read can still be removed.
fn server_name_and_agents(conn: &Connection, id: &str) -> Result<Option<(String, Vec<AgentId>)>> {
    let name = conn
        .query_row("SELECT name FROM global_mcp_server WHERE id = ?1", [id], |row| row.get::<_, String>(0))
        .optional()?;
    let Some(name) = name else { return Ok(None) };
    let mut stmt = conn.prepare("SELECT agent_id FROM global_mcp_connection WHERE server_id = ?1 ORDER BY created_at, agent_id")?;
    let agents = stmt
        .query_map([id], |row| row.get(0))?
        .collect::<crate::storage::sql::Result<Vec<String>>>()?;
    Ok(Some((name, agents)))
}

/// `None` for a row a newer build wrote with words this one does not know.
fn event_from_row(row: &crate::storage::sql::Row) -> crate::storage::sql::Result<Option<InstallEvent>> {
    let subject: String = row.get(1)?;
    let action: String = row.get(5)?;
    let fields: String = row.get(6)?;
    let at: String = row.get(7)?;
    let (Some(subject), Some(action)) = (InstallSubject::parse(&subject), InstallAction::parse(&action)) else {
        return Ok(None);
    };
    Ok(Some(InstallEvent {
        seq: row.get(0)?,
        subject,
        subject_id: row.get(2)?,
        subject_name: row.get(3)?,
        actor: row.get(4)?,
        action,
        fields: serde_json::from_str(&fields).unwrap_or_default(),
        at: parse_time(&at),
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        encryption::storage_tests::{Harness, file_backed, raw_value},
        schema::Integration,
        storage::integration::IntegrationStorage,
    };

    const HEADER: &str = "Bearer global-secret-abc123";

    fn server(id: &str, name: &str) -> GlobalServer {
        GlobalServer {
            id: id.into(),
            name: name.into(),
            description: "Issues and code".into(),
            settings: json!({"transport": "http", "uri": "http://x/mcp", "headers": {"Authorization": HEADER}}),
            enabled: true,
            agents: vec![],
            created_by: "root".into(),
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        }
    }

    fn own(id: &str, name: &str) -> Integration {
        let mut own = server(id, name).as_integration("");
        own.agents = vec![];
        own
    }

    fn did(action: InstallAction) -> [InstallEventDraft; 1] {
        [InstallEventDraft::new("root", action)]
    }

    fn connected() -> EventDraft {
        EventDraft::new(Requester::User("ann".into()), EventAction::Connected)
    }

    async fn with_server(id: &str, name: &str) -> Harness {
        let h = file_backed();
        h.storage.save_global_server(&server(id, name), &did(InstallAction::Created)).await.unwrap();
        h
    }

    fn code(result: Result<impl std::fmt::Debug>) -> &'static str {
        result.unwrap_err().downcast::<IntegrationConflict>().expect("a conflict").code()
    }

    #[tokio::test]
    async fn install_integrations_switch_records_only_real_changes() {
        let s = file_backed().storage;
        assert_eq!(s.install_revision().await.unwrap(), 0);
        assert!(!s.set_kind_on("shell", "Shell", true, "root").await.unwrap(), "on is the default");
        assert_eq!(s.install_revision().await.unwrap(), 0);

        assert!(s.set_kind_on("shell", "Shell", false, "root").await.unwrap());
        assert!(!s.set_kind_on("shell", "Shell", false, "ann").await.unwrap());
        let off = s.list_kinds_off().await.unwrap();
        assert_eq!((off[0].kind.as_str(), off[0].turned_off_by.as_str()), ("shell", "root"));
        let first = s.install_revision().await.unwrap();

        assert!(s.set_kind_on("shell", "Shell", true, "ann").await.unwrap());
        assert!(s.list_kinds_off().await.unwrap().is_empty());
        assert!(s.install_revision().await.unwrap() > first);

        let events = s.list_install_events(None, 10).await.unwrap();
        let seen: Vec<_> = events.iter().map(|e| (e.action, e.actor.as_str(), e.subject_name.as_str())).collect();
        assert_eq!(seen, [(InstallAction::TurnedOn, "ann", "Shell"), (InstallAction::TurnedOff, "root", "Shell")]);
        let older = s.list_install_events(Some(events[0].seq), 10).await.unwrap();
        assert_eq!(older, events[1..]);
    }

    #[tokio::test]
    async fn install_integrations_server_round_trips_with_its_agents() {
        let s = with_server("g", "github").await.storage;
        assert!(s.set_connection("g", "a", true, &connected()).await.unwrap());
        assert!(!s.set_connection("g", "a", true, &connected()).await.unwrap(), "already connected");

        let got = s.get_global_server("g").await.unwrap().unwrap();
        assert_eq!((got.name.as_str(), got.description.as_str(), got.enabled), ("github", "Issues and code", true));
        assert_eq!(got.settings["headers"]["Authorization"], HEADER);
        assert_eq!(got.agents, ["a"]);
        assert_eq!(s.connected_servers("a").await.unwrap().len(), 1);
        assert!(s.connected_servers("b").await.unwrap().is_empty());

        let mut edited = got.clone();
        edited.enabled = false;
        assert_eq!(s.save_global_server(&edited, &did(InstallAction::TurnedOff)).await.unwrap(), ["a"]);
        assert!(!s.connected_servers("a").await.unwrap()[0].enabled, "off, and still connected");

        let events = s.list_events("a", None, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].action, events[0].integration_name.as_str()), (EventAction::Connected, "github"));
    }

    #[tokio::test]
    async fn install_integrations_deleting_a_server_disconnects_and_tells_each_agent() {
        let s = with_server("g", "github").await.storage;
        for agent in ["a", "b"] {
            s.set_connection("g", agent, true, &connected()).await.unwrap();
        }
        let before = s.install_revision().await.unwrap();
        let mut agents = s.delete_global_server("g", "root").await.unwrap();
        agents.sort();
        assert_eq!(agents, ["a", "b"]);
        assert!(s.get_global_server("g").await.unwrap().is_none());
        assert!(s.connected_servers("a").await.unwrap().is_empty());
        assert!(s.install_revision().await.unwrap() > before);
        let last = &s.list_events("b", None, None, 1).await.unwrap()[0];
        assert_eq!((last.action, &last.actor), (EventAction::Disconnected, &Requester::User("root".into())));
        assert!(s.delete_global_server("g", "root").await.unwrap().is_empty(), "nothing left to delete");
    }

    /// One agent never ends up with two servers of one name, whichever came first.
    #[tokio::test]
    async fn install_integrations_keep_server_names_apart() {
        let s = with_server("g", "github").await.storage;
        let event = EventDraft::new(Requester::User("ann".into()), EventAction::Created);
        assert_eq!(code(s.save_global_server(&server("g2", "github"), &[]).await), "name_in_use");

        // Its own first, then connecting.
        s.save_integration(&own("1", "github"), Some("a"), std::slice::from_ref(&event)).await.unwrap();
        assert_eq!(code(s.set_connection("g", "a", true, &connected()).await), "name_in_use_on_agent");

        // Connected first, even to one that is off, then its own.
        s.set_connection("g", "b", true, &connected()).await.unwrap();
        let mut off = server("g", "github");
        off.enabled = false;
        s.save_global_server(&off, &[]).await.unwrap();
        assert_eq!(code(s.save_integration(&own("2", "github"), Some("b"), std::slice::from_ref(&event)).await), "name_in_use_on_agent");
        s.save_integration(&own("3", "tracker"), Some("b"), std::slice::from_ref(&event)).await.unwrap();
        assert_eq!(code(s.save_integration(&own("3", "github"), None, &[event]).await), "name_in_use_on_agent");

        // Renaming the global one into a name its agent has.
        let err = s.save_global_server(&server("g", "tracker"), &[]).await.unwrap_err();
        assert_eq!(err.to_string(), "1 connected agent already has a server named 'tracker'");
        assert_eq!(code(Err::<(), _>(err)), "name_in_use_on_agents");
        assert_eq!(s.get_global_server("g").await.unwrap().unwrap().name, "github");
    }

    #[tokio::test]
    async fn install_integrations_forget_a_deleted_agent() {
        let s = with_server("g", "github").await.storage;
        for agent in ["a", "b"] {
            s.set_connection("g", agent, true, &connected()).await.unwrap();
        }
        s.delete_agent_integrations("a").await.unwrap();
        assert_eq!(s.get_global_server("g").await.unwrap().unwrap().agents, ["b"]);
    }

    #[tokio::test]
    async fn install_integrations_secrets_are_stored_encrypted_and_never_recorded() {
        let h = with_server("g", "github").await;
        let s = &h.storage;
        let mut edit = InstallEventDraft::new("root", InstallAction::Edited);
        edit.fields = vec!["headers".into()];
        s.save_global_server(&server("g", "github"), &[edit]).await.unwrap();

        let stored = raw_value(s, "SELECT settings FROM global_mcp_server WHERE id = 'g'", &[]);
        assert!(stored.contains("http://x/mcp") && !stored.contains("global-secret"), "{stored}");
        let recorded = format!("{:?}", s.list_install_events(None, 10).await.unwrap());
        assert!(recorded.contains("headers") && !recorded.contains("global-secret"), "{recorded}");

        // Moved onto an agent's own server, the encrypted value is worthless.
        let event = EventDraft::new(Requester::User("ann".into()), EventAction::Created);
        s.save_integration(&own("1", "mine"), Some("a"), &[event]).await.unwrap();
        s.conn.lock().unwrap().execute("UPDATE integration SET settings = ?1 WHERE id = '1'", [&stored]).unwrap();
        assert!(s.get_integration("1").await.is_err());
    }

    crate::postgres_tests!(
        install_integrations_switch_records_only_real_changes,
        install_integrations_server_round_trips_with_its_agents,
        install_integrations_deleting_a_server_disconnects_and_tells_each_agent,
        install_integrations_keep_server_names_apart,
        install_integrations_forget_a_deleted_agent,
        install_integrations_secrets_are_stored_encrypted_and_never_recorded,
    );
}
