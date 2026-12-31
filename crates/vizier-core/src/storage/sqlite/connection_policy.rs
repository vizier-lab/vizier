use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, anyhow};

use crate::{
    schema::{
        AgentId, EventDraft, InstallEventDraft, InstallSubject, IntegrationFamily,
        policy::{Availability, ConnectionPolicy, HeldSetting, Hold, PolicyRule, PolicySubject, PolicySubjectKind},
    },
    storage::{
        connection_policy::ConnectionPolicyStorage,
        integration::IntegrationConflict,
        sql::{Connection, OptionalExtension, params},
        sqlite::{
            SqlStorage,
            install_integration::{LOCK, record_install},
            integration::record,
        },
    },
};

const ALL: &str = "all";
const CHOSEN: &str = "chosen";

fn subject(kind: String, id: String) -> Result<PolicySubject> {
    let kind = PolicySubjectKind::parse(&kind).ok_or_else(|| anyhow!("unknown policy subject '{kind}'"))?;
    Ok(PolicySubject { kind, id })
}

/// What can't be read is an error, never skipped: a rule left out could be the one that requires
/// a guard.
fn load(conn: &Connection) -> Result<Vec<ConnectionPolicy>> {
    let mut stmt = conn.prepare("SELECT id, subject_kind, subject, scope, availability FROM connection_policy ORDER BY subject_kind, subject")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<crate::storage::sql::Result<Vec<_>>>()?;
    drop(stmt);
    if rows.is_empty() {
        return Ok(vec![]);
    }

    let mut settings: BTreeMap<String, BTreeMap<String, HeldSetting>> = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT policy_id, field, hold, value FROM connection_policy_setting")?;
    for row in stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?))
    })? {
        let (policy, field, hold, value) = row?;
        let hold = Hold::parse(&hold).ok_or_else(|| anyhow!("unknown hold '{hold}' on a policy setting"))?;
        let value = serde_json::from_str(&value).with_context(|| format!("the policy setting '{field}' is unreadable"))?;
        settings.entry(policy).or_default().insert(field, HeldSetting { hold, value });
    }
    drop(stmt);
    let mut agents: BTreeMap<String, BTreeSet<AgentId>> = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT policy_id, agent_id FROM connection_policy_agent")?;
    for row in stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
        let (policy, agent) = row?;
        agents.entry(policy).or_default().insert(agent);
    }

    let mut out: BTreeMap<PolicySubject, ConnectionPolicy> = BTreeMap::new();
    for (id, kind, subject_id, scope, availability) in rows {
        let subject = subject(kind, subject_id)?;
        let rule = PolicyRule {
            availability: Availability::parse(&availability)
                .ok_or_else(|| anyhow!("unknown availability '{availability}' in a policy"))?,
            settings: settings.remove(&id).unwrap_or_default(),
        };
        let policy = out.entry(subject.clone()).or_insert_with(|| ConnectionPolicy::new(subject));
        match scope.as_str() {
            ALL => policy.all = rule,
            CHOSEN => {
                policy.chosen.rule = rule;
                policy.chosen.agents = agents.remove(&id).unwrap_or_default();
            }
            other => return Err(anyhow!("unknown policy scope '{other}'")),
        }
    }
    Ok(out.into_values().collect())
}

fn count_named(conn: &Connection, name: &str, agents: Option<&BTreeSet<AgentId>>) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT a.agent_id FROM integration_attachment a JOIN integration i ON i.id = a.integration_id \
         WHERE i.family = 'mcp' AND i.name = ?1",
    )?;
    let having = stmt.query_map([name], |row| row.get(0))?.collect::<crate::storage::sql::Result<Vec<AgentId>>>()?;
    Ok(having.iter().filter(|agent| agents.is_none_or(|agents| agents.contains(*agent))).count())
}

/// The agents a policy requires its subject on, `None` for all of them, there now or later.
fn required_agents(policy: &ConnectionPolicy) -> Option<&BTreeSet<AgentId>> {
    (policy.all.availability != Availability::Required).then_some(&policy.chosen.agents)
}

/// Refuse to turn off or delete what a policy requires; the policy is lifted first.
pub(super) fn check_not_required(conn: &Connection, subject: &PolicySubject, name: &str) -> Result<()> {
    let required = load(conn)?.iter().any(|policy| policy.subject == *subject && policy.requires_any());
    match required {
        true => Err(IntegrationConflict::Required { id: subject.id.clone(), name: name.to_string() }.into()),
        false => Ok(()),
    }
}

/// Refuse `name` for server `id` of `agent_id` while another, global one by that name is required
/// on the agent.
pub(super) fn check_required_name(conn: &Connection, id: &str, name: &str, agent_id: &str) -> Result<()> {
    let server = conn
        .query_row("SELECT id FROM global_mcp_server WHERE name = ?1 AND id != ?2", [name, id], |row| row.get::<_, String>(0))
        .optional()?;
    let Some(server) = server else { return Ok(()) };
    let subject = PolicySubject::server(server);
    let required = load(conn)?
        .iter()
        .any(|policy| policy.subject == subject && policy.for_agent(agent_id).availability == Availability::Required);
    match required {
        true => Err(IntegrationConflict::Required { id: subject.id, name: name.to_string() }.into()),
        false => Ok(()),
    }
}

/// Refuse a new name for global server `id` that an agent it is required on uses itself.
pub(super) fn check_rename_of_required(conn: &Connection, id: &str, name: &str) -> Result<()> {
    let subject = PolicySubject::server(id);
    let Some(policy) = load(conn)?.into_iter().find(|policy| policy.subject == subject && policy.requires_any()) else {
        return Ok(());
    };
    match count_named(conn, name, required_agents(&policy))? {
        0 => Ok(()),
        count => Err(IntegrationConflict::NameInUseOnAgents { count, name: name.to_string() }.into()),
    }
}

pub(super) fn delete_policy(conn: &Connection, subject: &PolicySubject) -> Result<()> {
    let key = params![subject.kind.as_str(), subject.id];
    for table in ["connection_policy_setting", "connection_policy_agent"] {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE policy_id IN \
                 (SELECT id FROM connection_policy WHERE subject_kind = ?1 AND subject = ?2)"
            ),
            key,
        )?;
    }
    conn.execute("DELETE FROM connection_policy WHERE subject_kind = ?1 AND subject = ?2", key)?;
    Ok(())
}

/// Forget a deleted agent.
pub(super) fn delete_agent(conn: &Connection, agent_id: &str) -> Result<()> {
    conn.execute("DELETE FROM connection_policy_agent WHERE agent_id = ?1", [agent_id])?;
    conn.execute("DELETE FROM policy_opt_out WHERE agent_id = ?1", [agent_id])?;
    Ok(())
}

fn check_can_require(conn: &Connection, policy: &ConnectionPolicy, name: &str) -> Result<()> {
    let off: i64 = match policy.subject.kind {
        PolicySubjectKind::Addon => {
            conn.query_row("SELECT COUNT(*) FROM integration_kind_off WHERE kind = ?1", [&policy.subject.id], |row| row.get(0))?
        }
        PolicySubjectKind::Server => conn.query_row(
            "SELECT COUNT(*) FROM global_mcp_server WHERE id = ?1 AND enabled = 0",
            [&policy.subject.id],
            |row| row.get(0),
        )?,
    };
    if off > 0 {
        return Err(IntegrationConflict::TurnedOff { id: policy.subject.id.clone(), name: name.to_string() }.into());
    }
    if policy.subject.kind == PolicySubjectKind::Server {
        let count = count_named(conn, name, required_agents(policy))?;
        if count > 0 {
            return Err(IntegrationConflict::NameInUseOnAgents { count, name: name.to_string() }.into());
        }
    }
    Ok(())
}

#[async_trait::async_trait]
impl ConnectionPolicyStorage for SqlStorage {
    async fn list_policies(&self) -> Result<Vec<ConnectionPolicy>> {
        load(&self.conn.lock()?)
    }

    async fn set_policy(&self, policy: &ConnectionPolicy, name: &str, event: &InstallEventDraft) -> Result<()> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        if policy.requires_any() {
            check_can_require(&tx, policy, name)?;
        }
        delete_policy(&tx, &policy.subject)?;
        let nobody = BTreeSet::new();
        let rules = [(ALL, &policy.all, &nobody), (CHOSEN, &policy.chosen.rule, &policy.chosen.agents)];
        for (scope, rule, agents) in rules {
            // Chosen agents with an empty rule still mean something: a default doesn't reach them.
            if rule.is_empty() && agents.is_empty() {
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO connection_policy (id, subject_kind, subject, scope, availability, updated_by, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    policy.subject.kind.as_str(),
                    policy.subject.id,
                    scope,
                    rule.availability.as_str(),
                    event.actor,
                    crate::time::stored_now()
                ],
            )?;
            for (field, held) in &rule.settings {
                tx.execute(
                    "INSERT INTO connection_policy_setting (policy_id, field, hold, value) VALUES (?1, ?2, ?3, ?4)",
                    params![id, field, held.hold.as_str(), serde_json::to_string(&held.value)?],
                )?;
            }
            for agent in agents {
                tx.execute("INSERT INTO connection_policy_agent (policy_id, agent_id) VALUES (?1, ?2)", params![id, agent])?;
            }
        }
        let recorded = match policy.subject.kind {
            PolicySubjectKind::Addon => InstallSubject::Kind,
            PolicySubjectKind::Server => InstallSubject::Server,
        };
        record_install(&tx, recorded, &policy.subject.id, name, event)?;
        tx.commit()?;
        Ok(())
    }

    async fn opt_outs(&self, agent_id: &str) -> Result<BTreeSet<PolicySubject>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT subject_kind, subject FROM policy_opt_out WHERE agent_id = ?1")?;
        let rows = stmt
            .query_map([agent_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<crate::storage::sql::Result<Vec<(String, String)>>>()?;
        rows.into_iter().map(|(kind, id)| subject(kind, id)).collect()
    }

    async fn list_opt_outs(&self) -> Result<BTreeSet<(PolicySubject, AgentId)>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT subject_kind, subject, agent_id FROM policy_opt_out")?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<crate::storage::sql::Result<Vec<(String, String, String)>>>()?;
        rows.into_iter().map(|(kind, id, agent)| Ok((subject(kind, id)?, agent))).collect()
    }

    async fn set_opt_out(
        &self,
        subject: &PolicySubject,
        name: &str,
        agent_id: &str,
        out: bool,
        event: &EventDraft,
    ) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let changed = if out {
            tx.execute(
                "INSERT INTO policy_opt_out (subject_kind, subject, agent_id, opted_by, opted_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
                params![
                    subject.kind.as_str(),
                    subject.id,
                    agent_id,
                    serde_json::to_string(&event.actor)?,
                    crate::time::stored_now()
                ],
            )?
        } else {
            tx.execute(
                "DELETE FROM policy_opt_out WHERE subject_kind = ?1 AND subject = ?2 AND agent_id = ?3",
                params![subject.kind.as_str(), subject.id, agent_id],
            )?
        } > 0;
        if changed {
            let family = match subject.kind {
                PolicySubjectKind::Addon => IntegrationFamily::Addon,
                PolicySubjectKind::Server => IntegrationFamily::Mcp,
            };
            record(&tx, &[agent_id.to_string()], Some(&subject.id), name, family, event)?;
        }
        tx.commit()?;
        Ok(changed)
    }

    async fn count_own_servers_named(&self, name: &str, agents: Option<&BTreeSet<AgentId>>) -> Result<usize> {
        count_named(&self.conn.lock()?, name, agents)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        encryption::storage_tests::file_backed,
        schema::{EventAction, GlobalServer, InstallAction, Requester, policy::ChosenRule},
        storage::{install_integration::InstallIntegrationStorage, integration::IntegrationStorage},
    };

    fn did(action: InstallAction) -> InstallEventDraft {
        InstallEventDraft::new("root", action)
    }

    fn server(id: &str, name: &str, enabled: bool) -> GlobalServer {
        GlobalServer {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            settings: json!({"transport": "http", "uri": "http://x/mcp"}),
            enabled,
            agents: vec![],
            created_by: "root".into(),
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        }
    }

    fn required(subject: PolicySubject) -> ConnectionPolicy {
        let mut policy = ConnectionPolicy::new(subject);
        policy.all.availability = Availability::Required;
        policy
    }

    fn code(result: Result<impl std::fmt::Debug>) -> &'static str {
        result.unwrap_err().downcast::<IntegrationConflict>().expect("a conflict").code()
    }

    #[tokio::test]
    async fn a_policy_reads_back_as_saved_and_every_save_moves_the_revision() {
        let s = file_backed().storage;
        let held = |hold, value| HeldSetting { hold, value };
        let mut policy = ConnectionPolicy::new(PolicySubject::addon("brave_search"));
        policy.all.availability = Availability::Default;
        policy.all.settings.insert("api_key".into(), held(Hold::Locked, json!("${global:secret:BRAVE}")));
        policy.all.settings.insert("count".into(), held(Hold::Default, json!(10)));
        policy.chosen = ChosenRule {
            agents: ["a".to_string(), "b".to_string()].into(),
            rule: PolicyRule { availability: Availability::Required, settings: Default::default() },
        };
        s.set_policy(&policy, "Brave Search", &did(InstallAction::Required)).await.unwrap();
        assert_eq!(s.list_policies().await.unwrap(), [policy.clone()]);
        assert_eq!(s.install_revision().await.unwrap(), 1);

        policy.all.settings.remove("count");
        s.set_policy(&policy, "Brave Search", &did(InstallAction::Edited)).await.unwrap();
        assert_eq!(s.list_policies().await.unwrap(), [policy.clone()], "it is replaced whole");

        let nothing = ConnectionPolicy::new(policy.subject);
        s.set_policy(&nothing, "Brave Search", &did(InstallAction::MadeAvailable)).await.unwrap();
        assert!(s.list_policies().await.unwrap().is_empty());
        assert_eq!(s.install_revision().await.unwrap(), 3);
    }

    #[tokio::test]
    async fn what_is_turned_off_is_not_required_and_what_is_required_is_not_turned_off() {
        let s = file_backed().storage;
        s.set_kind_on("shell", "Shell", false, "root").await.unwrap();
        let shell = required(PolicySubject::addon("shell"));
        assert_eq!(code(s.set_policy(&shell, "Shell", &did(InstallAction::Required)).await), "turned_off");
        s.save_global_server(&server("s", "github", false), &[did(InstallAction::Created)]).await.unwrap();
        let github = required(PolicySubject::server("s"));
        assert_eq!(code(s.set_policy(&github, "github", &did(InstallAction::Required)).await), "turned_off");
        assert!(s.list_policies().await.unwrap().is_empty(), "a refused policy leaves nothing");

        s.set_kind_on("shell", "Shell", true, "root").await.unwrap();
        s.set_policy(&shell, "Shell", &did(InstallAction::Required)).await.unwrap();
        assert_eq!(code(s.set_kind_on("shell", "Shell", false, "root").await), "set_by_administrator");
        s.save_global_server(&server("s", "github", true), &[did(InstallAction::TurnedOn)]).await.unwrap();
        s.set_policy(&github, "github", &did(InstallAction::Required)).await.unwrap();
        let off = s.save_global_server(&server("s", "github", false), &[did(InstallAction::TurnedOff)]).await;
        assert_eq!(code(off), "set_by_administrator");
    }

    #[tokio::test]
    async fn an_agents_own_server_keeps_its_name_from_being_required() {
        let s = file_backed().storage;
        s.save_global_server(&server("s", "github", true), &[did(InstallAction::Created)]).await.unwrap();
        let own = server("own", "github", true).as_integration("a");
        let created = EventDraft::new(Requester::User("ann".into()), EventAction::Created);
        s.save_integration(&own, Some("a"), std::slice::from_ref(&created)).await.unwrap();

        let everyone = required(PolicySubject::server("s"));
        let refused = s.set_policy(&everyone, "github", &did(InstallAction::Required)).await;
        assert_eq!(code(refused), "name_in_use_on_agents");
        let mut others = ConnectionPolicy::new(PolicySubject::server("s"));
        others.chosen.agents = ["b".to_string()].into();
        others.chosen.rule.availability = Availability::Required;
        s.set_policy(&others, "github", &did(InstallAction::Required)).await.unwrap();

        let second = server("own2", "github", true).as_integration("b");
        assert_eq!(code(s.save_integration(&second, Some("b"), std::slice::from_ref(&created)).await), "set_by_administrator");
        assert_eq!(s.count_own_servers_named("github", None).await.unwrap(), 1);
        let only_b = ["b".to_string()].into();
        assert_eq!(s.count_own_servers_named("github", Some(&only_b)).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn an_opt_out_is_kept_once_and_taken_back() {
        let s = file_backed().storage;
        let shell = PolicySubject::addon("shell");
        let event = EventDraft::new(Requester::User("ann".into()), EventAction::Disabled);
        assert!(s.set_opt_out(&shell, "Shell", "a", true, &event).await.unwrap());
        assert!(!s.set_opt_out(&shell, "Shell", "a", true, &event).await.unwrap());
        assert_eq!(s.opt_outs("a").await.unwrap(), [shell.clone()].into());
        assert!(s.opt_outs("b").await.unwrap().is_empty());
        assert_eq!(s.list_opt_outs().await.unwrap(), [(shell.clone(), "a".to_string())].into());
        assert!(s.set_opt_out(&shell, "Shell", "a", false, &event).await.unwrap());
        assert!(s.opt_outs("a").await.unwrap().is_empty());
    }
}
