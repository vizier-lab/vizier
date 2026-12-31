//! What an agent may use right now: its own integrations and the global servers it is connected
//! to, with what an administrator decided laid over them and without what the install turned off.
//!
//! Anything that acts on an integration asks here. `IntegrationStorage::list_agent_integrations`
//! returns what is stored, which a switch does not change; it is for showing and managing.

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::Result;

use crate::{
    agents::mcp::NOT_SET_UP,
    integrations::{IntegrationKinds, policy, resolve},
    schema::{GlobalServer, Integration},
    storage::{
        VizierStorage, install_integration::InstallIntegrationStorage, secret::SecretStorage,
    },
};

#[derive(Debug, Clone, Default)]
pub struct InUse {
    /// Its own integrations that are on and not turned off for the install, then the connected
    /// global servers that are on, each as an integration of kind `mcp` with the server's id.
    pub integrations: Vec<Integration>,
    /// Ids of its own integrations and connected servers that the install turned off.
    pub turned_off: HashSet<String>,
    /// Why some of its connections can't be used although they are on, by id: a secret they refer
    /// to is missing or doesn't fit.
    pub unusable: HashMap<String, String>,
    /// Kinds of addon an administrator requires on it, whether or not they can be used.
    pub required: BTreeSet<String>,
    /// The install revision this was read at, or an older one.
    pub revision: i64,
    /// How many changes the agent's secrets had seen when they were read, or an older count.
    /// `None` when no connection refers to one, so there is nothing to watch.
    pub secrets_seen: Option<i64>,
}

impl InUse {
    pub fn has_kind(&self, kind: &str) -> bool {
        self.integrations.iter().any(|integration| integration.kind == kind)
    }
}

/// The secrets its connections refer to are filled in, so what this returns is for use only:
/// never to be shown or saved.
pub async fn in_use(storage: &VizierStorage, kinds: &IntegrationKinds, agent_id: &str) -> Result<InUse> {
    // First: a change landing between these reads then leaves an older revision here, so the
    // next start of work looks again.
    let revision = storage.install_revision().await?;
    let off = kinds_off(storage).await?;
    let (connections, policies) = policy::connections(storage, kinds, agent_id).await?;
    let mut out = select(agent_id, connections.integrations, connections.servers, &off, revision);
    out.required = policies.required_addons();
    // Before the values, for the same reason as the revision.
    if resolve::uses_agent_secrets(kinds, &out.integrations) {
        out.secrets_seen = Some(storage.agent_secret_revision(agent_id).await?);
    }
    let resolved = resolve::resolve(storage, kinds, std::mem::take(&mut out.integrations)).await?;
    out.integrations = resolved.usable;
    out.unusable = resolved.unusable;
    for mut integration in std::mem::take(&mut out.integrations) {
        if let Some(held) = connections.held.get(&integration.id)
            && !resolve::fill_held(storage, kinds, &mut integration, held).await?
        {
            out.unusable.insert(integration.id, NOT_SET_UP.to_string());
            continue;
        }
        out.integrations.push(integration);
    }
    Ok(out)
}

/// The kinds turned off for the install.
pub async fn kinds_off(storage: &VizierStorage) -> Result<HashSet<String>> {
    Ok(storage.list_kinds_off().await?.into_iter().map(|off| off.kind).collect())
}

fn select(agent_id: &str, own: Vec<Integration>, servers: Vec<GlobalServer>, off: &HashSet<String>, revision: i64) -> InUse {
    let mut out = InUse { revision, ..Default::default() };
    for integration in own {
        if off.contains(&integration.kind) {
            out.turned_off.insert(integration.id);
        } else if integration.enabled {
            out.integrations.push(integration);
        }
    }
    for server in servers {
        if server.enabled {
            out.integrations.push(server.as_integration(agent_id));
        } else {
            out.turned_off.insert(server.id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::schema::{IntegrationFamily, MCP_KIND};

    fn own(id: &str, kind: &str, family: IntegrationFamily, enabled: bool) -> Integration {
        Integration {
            id: id.into(),
            kind: kind.into(),
            family,
            name: id.into(),
            settings: json!({}),
            enabled,
            creator: None,
            agents: vec!["a".into()],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
            global: false,
            secret_values: Default::default(),
        }
    }

    fn server(id: &str, enabled: bool) -> GlobalServer {
        GlobalServer {
            id: id.into(),
            name: format!("{id}-name"),
            description: String::new(),
            settings: json!({"transport": "http", "uri": "http://x"}),
            enabled,
            agents: vec!["a".into(), "b".into()],
            created_by: "root".into(),
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        }
    }

    fn used(out: &InUse) -> Vec<&str> {
        out.integrations.iter().map(|i| i.id.as_str()).collect()
    }

    /// The agent's own switch and the install's, in every combination.
    #[test]
    fn install_integrations_decide_with_the_agents_own_switch() {
        for (mine, install, uses, turned_off) in
            [(true, true, true, false), (true, false, false, true), (false, true, false, false), (false, false, false, true)]
        {
            let off: HashSet<String> = if install { HashSet::new() } else { HashSet::from(["shell".to_string()]) };
            let out = select("a", vec![own("1", "shell", IntegrationFamily::Addon, mine)], vec![], &off, 7);
            assert_eq!(out.has_kind("shell"), uses, "agent {mine}, install {install}");
            assert_eq!(out.turned_off.contains("1"), turned_off, "agent {mine}, install {install}");
            assert_eq!(out.revision, 7);
        }
    }

    #[test]
    fn install_integrations_give_a_connected_server_as_an_mcp_integration() {
        let out = select("a", vec![], vec![server("on", true), server("off", false)], &HashSet::new(), 0);
        assert_eq!(used(&out), ["on"]);
        assert!(out.turned_off.contains("off"));
        let given = &out.integrations[0];
        assert_eq!((given.kind.as_str(), given.name.as_str(), given.family), (MCP_KIND, "on-name", IntegrationFamily::Mcp));
        assert_eq!(given.settings["uri"], "http://x");
        assert_eq!(given.agents, ["a"], "only this agent, not the others connected to it");
    }

    /// The switch for agents' own servers leaves the global ones alone.
    #[test]
    fn install_integrations_keep_global_servers_when_own_servers_are_off() {
        let off = HashSet::from([MCP_KIND.to_string()]);
        let out = select("a", vec![own("mine", MCP_KIND, IntegrationFamily::Mcp, true)], vec![server("shared", true)], &off, 0);
        assert_eq!(used(&out), ["shared"]);
        assert!(out.turned_off.contains("mine"));
    }
}
