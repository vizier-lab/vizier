use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::refused;
use crate::{
    agents::tools::{
        ToolCategory, ToolContext, VizierTool,
        self_integrations::{global_server_named, global_servers},
    },
    dependencies::VizierDependencies,
    error::VizierError,
    integrations::service::IntegrationPatch,
    metavizier::{
        Acting, acting,
        record::{Done, recorded},
        target,
    },
    schema::{AgentConfig, Integration, agent_change::AgentChangeAction},
    service::{
        Services,
        integrations::{self as service, CreateIntegration, IntegrationItem},
    },
    storage::integration::IntegrationStorage,
};

/// One integration as these tools show it. Whoever reads the agent's answer must not be able to
/// link the account, so a pairing code is never part of it.
fn view(item: IntegrationItem) -> Value {
    let integration = item.integration;
    json!({
        "id": integration.id,
        "kind": integration.kind,
        "family": integration.family,
        "name": integration.name,
        "enabled": integration.enabled,
        "status": item.status.without_pairing_code(),
        "missing": integration.missing,
        "settings": integration.settings,
        "can_edit": item.can_edit,
    })
}

/// The integration `id` of the agent `agent_id`. Another agent's reads as missing.
async fn find(deps: &VizierDependencies, agent_id: &str, id: &str) -> Result<Integration, VizierError> {
    let integration = deps
        .storage
        .get_integration(id)
        .await
        .map_err(|e| VizierError(format!("could not read the integration: {e}")))?
        .filter(|integration| integration.agents.iter().any(|agent| agent == agent_id))
        .ok_or_else(|| VizierError(format!("no integration '{id}' on '{agent_id}'")))?;
    if integration.is_legacy() {
        return Err(VizierError(
            "it is linked to several agents, so it can only be changed from an agent's Integrations page".into(),
        ));
    }
    Ok(integration)
}

async fn current(services: &Services, acting: &Acting, agent_id: &str, id: &str) -> Result<Value, VizierError> {
    service::list(services, &acting.who, agent_id, None)
        .await
        .map_err(refused)?
        .items
        .into_iter()
        .find(|item| item.integration.id == id)
        .map(view)
        .ok_or_else(|| VizierError(format!("no integration '{id}' on '{agent_id}'")))
}

fn done(agent_id: &str, agent: AgentConfig, action: AgentChangeAction, name: &str) -> Done {
    Done {
        agent_id: agent_id.to_string(),
        agent_name: agent.name,
        owner_id: agent.owner_id,
        action,
        target: Some(name.to_string()),
        fields: vec![],
    }
}

fn with_warning(mut out: Value, warning: Option<String>) -> Value {
    if let Some(warning) = warning {
        out["warnings"] = json!([warning]);
    }
    out
}

macro_rules! tool {
    ($name:ident) => {
        pub struct $name {
            deps: VizierDependencies,
        }

        impl $name {
            pub fn new(deps: VizierDependencies) -> Self {
                Self { deps }
            }
        }
    };
}

tool!(ListAgentIntegrations);
tool!(AddIntegration);
tool!(ChangeIntegration);
tool!(RemoveIntegration);
tool!(ConnectAgentGlobalServer);

// --- metavizier_list_integrations ------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListArgs {
    /// The agent's id.
    pub agent_id: String,
}

#[async_trait::async_trait]
impl VizierTool for ListAgentIntegrations {
    type Input = ListArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_list_integrations".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "List another agent's addons, MCP servers and channels, with their status and settings, and the global MCP servers it can connect to. Secrets are masked.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        target(&self.deps, &acting, &args.agent_id).await?;
        let services = Services::new(self.deps.clone());
        let found = service::list(&services, &acting.who, &args.agent_id, None).await.map_err(refused)?;
        let integrations: Vec<Value> = found.items.into_iter().map(view).collect();
        let servers =
            service::list_global_servers(&services, &acting.who, &args.agent_id).await.map_err(refused)?.items;
        Ok(json!({ "integrations": integrations, "global_servers": global_servers(servers) }))
    }
}

// --- metavizier_add_integration --------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct AddArgs {
    /// The agent's id.
    pub agent_id: String,
    /// The kind, from metavizier_list_options: `mcp`, `brave_search`, `discord`, …
    pub kind: String,
    /// Its name. For an MCP server this names its tools: lowercase letters, digits, `-` and `_`.
    pub name: String,
    /// The kind's settings, keyed as metavizier_list_options shows them. A secret setting may hold
    /// `${secret:NAME}`, one of that agent's own secrets. Prefer it to a raw value.
    #[serde(default)]
    pub settings: Option<serde_json::Map<String, Value>>,
    /// Start it enabled (default true).
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[async_trait::async_trait]
impl VizierTool for AddIntegration {
    type Input = AddArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_add_integration".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Give another agent an addon, an MCP server or a channel. It applies from that agent's next turn, without a restart.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let agent = target(&self.deps, &acting, &args.agent_id).await?;
        let (services, who) = (Services::new(self.deps.clone()), acting.who.clone());
        let (item, warning) = recorded(&self.deps, &acting, async move {
            let input = CreateIntegration {
                kind: args.kind,
                name: args.name,
                settings: Value::Object(args.settings.unwrap_or_default()),
                enabled: args.enabled.unwrap_or(true),
            };
            let item = service::create(&services, &who, &args.agent_id, input).await?;
            let done = done(&args.agent_id, agent, AgentChangeAction::IntegrationAdded, &item.integration.name);
            Ok((item, done))
        })
        .await?;
        Ok(with_warning(view(item), warning))
    }
}

// --- metavizier_update_integration -----------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct UpdateArgs {
    /// The agent's id.
    pub agent_id: String,
    /// The integration's id, from metavizier_list_integrations.
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Only the settings to change. A masked secret sent back as it was shown is kept. A secret
    /// setting may hold `${secret:NAME}`, one of that agent's own secrets.
    #[serde(default)]
    pub settings: Option<serde_json::Map<String, Value>>,
    /// Turn it on or off.
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[async_trait::async_trait]
impl VizierTool for ChangeIntegration {
    type Input = UpdateArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_update_integration".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Change, turn on or turn off one of another agent's integrations. What you leave out stays as it is.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let agent = target(&self.deps, &acting, &args.agent_id).await?;
        let stored = find(&self.deps, &args.agent_id, &args.id).await?;

        let mut fields: Vec<String> = vec![];
        if args.name.as_ref().is_some_and(|name| name.trim() != stored.name) {
            fields.push("name".into());
        }
        // The service takes whole settings; the agent sends only what it changes.
        let settings = args.settings.map(|changes| {
            fields.extend(
                changes.iter().filter(|(key, value)| stored.settings.get(key) != Some(value)).map(|(key, _)| key.clone()),
            );
            let mut whole = stored.settings.as_object().cloned().unwrap_or_default();
            whole.extend(changes);
            Value::Object(whole)
        });
        if args.enabled.is_some_and(|enabled| enabled != stored.enabled) {
            fields.push("enabled".into());
        }
        let services = Services::new(self.deps.clone());
        if fields.is_empty() {
            return current(&services, &acting, &args.agent_id, &args.id).await;
        }
        let patch = IntegrationPatch { name: args.name, settings, enabled: args.enabled };

        let (changing, who, id, agent_id) = (services.clone(), acting.who.clone(), args.id.clone(), args.agent_id.clone());
        let ((), warning) = recorded(&self.deps, &acting, async move {
            let saved = service::update(&changing, &who, &id, patch).await?;
            let mut done = done(&agent_id, agent, AgentChangeAction::IntegrationEdited, &saved.integration.name);
            done.fields = fields;
            Ok(((), done))
        })
        .await?;
        let out = current(&services, &acting, &args.agent_id, &args.id).await?;
        Ok(with_warning(out, warning))
    }
}

// --- metavizier_remove_integration -----------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct RemoveArgs {
    /// The agent's id.
    pub agent_id: String,
    /// The integration's id, from metavizier_list_integrations.
    pub id: String,
}

#[async_trait::async_trait]
impl VizierTool for RemoveIntegration {
    type Input = RemoveArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_remove_integration".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Remove one of another agent's integrations, with its settings. To pause it instead, turn it off with metavizier_update_integration.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let agent = target(&self.deps, &acting, &args.agent_id).await?;
        let stored = find(&self.deps, &args.agent_id, &args.id).await?;
        let (services, who) = (Services::new(self.deps.clone()), acting.who.clone());
        let (id, agent_id) = (args.id.clone(), args.agent_id);
        let ((), warning) = recorded(&self.deps, &acting, async move {
            service::remove(&services, &who, &agent_id, &id).await?;
            Ok(((), done(&agent_id, agent, AgentChangeAction::IntegrationRemoved, &stored.name)))
        })
        .await?;
        Ok(with_warning(json!({ "removed": args.id }), warning))
    }
}

// --- metavizier_connect_global_server --------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ConnectAgentArgs {
    /// The agent's id.
    pub agent_id: String,
    /// The global server's name, from metavizier_list_integrations.
    pub name: String,
    /// `true` to connect the agent to it, `false` to disconnect.
    pub connected: bool,
}

#[async_trait::async_trait]
impl VizierTool for ConnectAgentGlobalServer {
    type Input = ConnectAgentArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_connect_global_server".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Connect another agent to a global MCP server an administrator set up, or disconnect it. It applies from that agent's next turn.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let agent = target(&self.deps, &acting, &args.agent_id).await?;
        let services = Services::new(self.deps.clone());
        // Only what the person asking could see on that agent.
        let listed = service::list_global_servers(&services, &acting.who, &args.agent_id).await.map_err(refused)?;
        if !listed.can_manage {
            return Err(VizierError("the person asking may not manage this agent's integrations".into()));
        }
        let server = global_server_named(&self.deps, &args.agent_id, &args.name).await?;
        let out = json!({ "agent_id": args.agent_id, "name": server.name, "connected": args.connected });
        if server.connected == args.connected {
            return Ok(out);
        }
        let who = acting.who.clone();
        let ((), warning) = recorded(&self.deps, &acting, async move {
            service::set_global_server(&services, &who, &args.agent_id, &server.id, args.connected).await?;
            let action = match args.connected {
                true => AgentChangeAction::IntegrationAdded,
                false => AgentChangeAction::IntegrationRemoved,
            };
            Ok(((), done(&args.agent_id, agent, action, &server.name)))
        })
        .await?;
        Ok(with_warning(out, warning))
    }
}
