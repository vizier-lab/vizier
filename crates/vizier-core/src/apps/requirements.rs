//! Whether an agent can drive all of an app (`specs/071-agent-apps` research D8, FR-023, FR-024):
//! what the manifest's functions call plus what it declares, held against what the agent has.
//! [`check`] is pure; [`facts`] gathers what it reads.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    manifest::{APP_TOOLS, Manifest},
    turn::{Fix, FixKind, Gap, Report},
};
use crate::{
    agents::tools::ToolCategory,
    custom_tools::calls::is_builtin,
    dependencies::VizierDependencies,
    sandbox::docs::python_identifier,
    schema::IntegrationFamily,
    storage::{
        agent::AgentStorage, custom_tool::CustomToolStorage, integration::IntegrationStorage,
        provider::CustomProviderStorage, secret::SecretStorage,
    },
};

/// The addon whose tools a script reads an image with.
const VISION_TOOL: &str = "read_image_file";

/// What an agent has, as far as it can be read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentFacts {
    pub agent_id: String,
    /// Every function it can call, with the category it is listed under. `None` when they
    /// cannot be read: the agent isn't running.
    pub tools: Option<BTreeMap<String, String>>,
    /// The addons switched on for it.
    pub addons: BTreeSet<String>,
    /// The MCP servers switched on for it, by name.
    pub servers: BTreeSet<String>,
    /// The names of its secrets; never values.
    pub secrets: BTreeSet<String>,
    /// Whether it can look at images; `None` when nothing says.
    pub vision: Option<bool>,
}

/// What tool names mean, read from every agent that could drive the app, so that a tool one
/// agent lacks is still named by where another one gets it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub categories: BTreeMap<String, String>,
    pub servers: BTreeSet<String>,
    /// Addon ids this build knows.
    pub addons: BTreeSet<String>,
}

impl Names {
    /// What `agents` between them say, with the addons this build knows.
    pub fn of<'a>(
        addons: impl IntoIterator<Item = String>,
        agents: impl IntoIterator<Item = &'a AgentFacts>,
    ) -> Self {
        let mut names = Self {
            addons: addons.into_iter().collect(),
            ..Default::default()
        };
        for agent in agents {
            for (tool, category) in agent.tools.iter().flatten() {
                names
                    .categories
                    .entry(tool.clone())
                    .or_insert_with(|| category.clone());
            }
            names.servers.extend(agent.servers.iter().cloned());
        }
        names
    }
}

/// One thing an app needs, whichever agent drives it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Requirement {
    /// Built-in tools of one category, which an agent's own settings switch on.
    Tools(String),
    /// A function that is neither built in, an addon's nor a server's.
    Tool(String),
    Addon(String),
    /// A connected MCP server.
    Server(String),
    Secret(String),
    Vision,
}

impl Requirement {
    /// `secret:CAL_TOKEN`, `mcp:calendar`, `addon:brave_search`, `tools:time`,
    /// `tool:my_function`, `model:vision`.
    pub fn key(&self) -> String {
        match self {
            Self::Tools(category) => format!("tools:{category}"),
            Self::Tool(name) => format!("tool:{name}"),
            Self::Addon(id) => format!("addon:{id}"),
            Self::Server(name) => format!("mcp:{name}"),
            Self::Secret(name) => format!("secret:{name}"),
            Self::Vision => "model:vision".into(),
        }
    }
}

/// What one requirement is needed for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Need {
    /// The functions it must offer.
    pub tools: BTreeSet<String>,
    /// The app's functions that stop working without it.
    pub functions: BTreeSet<String>,
}

fn is_category(name: &str) -> bool {
    ToolCategory::ALL.iter().any(|c| c.name() == name)
}

/// The start of every tool name of an addon or MCP server.
fn prefix(source: &str) -> String {
    format!("{}_", python_identifier(source))
}

/// Which requirement a call to `tool` belongs to.
fn source_of(tool: &str, manifest: &Manifest, names: &Names) -> Requirement {
    // What the manifest says the server offers decides first.
    for need in &manifest.requires.mcp {
        if need
            .tools
            .iter()
            .any(|t| python_identifier(&format!("{}_{t}", need.server)) == tool)
        {
            return Requirement::Server(need.server.clone());
        }
    }
    if let Some(category) = names.categories.get(tool) {
        if names.addons.contains(category) {
            return Requirement::Addon(category.clone());
        }
        // An MCP server's category is its name, or `<name>_mcp` when that name is taken.
        if let Some(server) = names.servers.iter().find(|server| {
            let key = python_identifier(server);
            (*category == **server || *category == key || *category == format!("{key}_mcp"))
                && tool.starts_with(&prefix(server))
        }) {
            return Requirement::Server(server.clone());
        }
        if is_category(category) {
            return Requirement::Tools(category.clone());
        }
        return Requirement::Tool(tool.to_string());
    }
    // Nobody who could drive the app has it: its name still tells an addon's or server's tool.
    if let Some(need) = manifest
        .requires
        .mcp
        .iter()
        .find(|need| tool.starts_with(&prefix(&need.server)))
    {
        return Requirement::Server(need.server.clone());
    }
    if let Some(id) = names
        .addons
        .iter()
        .chain(&manifest.requires.addons)
        .find(|id| tool.starts_with(&prefix(id)))
    {
        return Requirement::Addon(id.clone());
    }
    Requirement::Tool(tool.to_string())
}

/// Every function of the app that runs `direct` ones, through any chain of calls.
fn with_callers(manifest: &Manifest, direct: BTreeSet<String>) -> BTreeSet<String> {
    let mut all = direct;
    loop {
        let more: Vec<String> = manifest
            .functions
            .iter()
            .filter(|f| !all.contains(&f.name) && f.calls.iter().any(|call| all.contains(call)))
            .map(|f| f.name.clone())
            .collect();
        if more.is_empty() {
            return all;
        }
        all.extend(more);
    }
}

/// Everything the app needs: what its functions call, then what it declares.
pub fn needs(manifest: &Manifest, names: &Names) -> BTreeMap<Requirement, Need> {
    let own: BTreeSet<&str> = manifest.functions.iter().map(|f| f.name.as_str()).collect();
    let mut needs: BTreeMap<Requirement, Need> = BTreeMap::new();
    for function in &manifest.functions {
        for call in &function.calls {
            if own.contains(call.as_str()) || APP_TOOLS.contains(&call.as_str()) || is_builtin(call) {
                continue;
            }
            let need = needs.entry(source_of(call, manifest, names)).or_default();
            need.tools.insert(call.clone());
            need.functions.insert(function.name.clone());
        }
    }
    for server in &manifest.requires.mcp {
        let need = needs
            .entry(Requirement::Server(server.server.clone()))
            .or_default();
        need.tools.extend(
            server
                .tools
                .iter()
                .map(|tool| python_identifier(&format!("{}_{tool}", server.server))),
        );
    }
    for id in &manifest.requires.addons {
        needs.entry(Requirement::Addon(id.clone())).or_default();
    }
    for secret in &manifest.requires.secrets {
        // The functions that ask for it by that name.
        let readers = manifest
            .functions
            .iter()
            .filter(|f| {
                f.calls.iter().any(|c| c == "get_secret")
                    && [format!("\"{secret}\""), format!("'{secret}'")]
                        .iter()
                        .any(|quoted| f.script.contains(quoted))
            })
            .map(|f| f.name.clone());
        needs
            .entry(Requirement::Secret(secret.clone()))
            .or_default()
            .functions
            .extend(readers);
    }
    if manifest.requires.model.vision {
        let readers = manifest
            .functions
            .iter()
            .filter(|f| f.calls.iter().any(|c| c == VISION_TOOL))
            .map(|f| f.name.clone());
        needs
            .entry(Requirement::Vision)
            .or_default()
            .functions
            .extend(readers);
    }
    for need in needs.values_mut() {
        need.functions = with_callers(manifest, std::mem::take(&mut need.functions));
    }
    needs
}

/// Why `agent` does not meet a requirement, or `None` when it does.
fn lacking(requirement: &Requirement, need: &Need, agent: &AgentFacts) -> Option<(String, FixKind)> {
    // The needed functions the agent does not offer, when they can be read.
    let missing = || {
        agent.tools.as_ref().map(|tools| {
            need.tools
                .iter()
                .filter(|tool| !tools.contains_key(*tool))
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    let unchecked = "can't be checked while the agent isn't running".to_string();
    let offered = |fix: FixKind| match missing() {
        None if need.tools.is_empty() => None,
        None => Some((unchecked.clone(), fix)),
        Some(gone) if gone.is_empty() => None,
        Some(gone) => Some((format!("does not offer {}", gone.join(", ")), fix)),
    };
    match requirement {
        Requirement::Secret(name) => (!agent.secrets.contains(name))
            .then(|| (format!("secret {name} not set"), FixKind::Secrets)),
        Requirement::Vision => (agent.vision == Some(false))
            .then(|| ("the model can't view images".to_string(), FixKind::Model)),
        Requirement::Server(name) => {
            if !agent.servers.contains(name) {
                Some((format!("{name} server not set up"), FixKind::Integrations))
            } else {
                offered(FixKind::Integrations)
            }
        }
        Requirement::Addon(id) => {
            if !agent.addons.contains(id) {
                Some((format!("{id} addon not set up"), FixKind::Integrations))
            } else {
                offered(FixKind::Integrations)
            }
        }
        // Built-in tools are switched on in the agent's own settings.
        Requirement::Tools(_) => offered(FixKind::Model),
        Requirement::Tool(_) => offered(FixKind::Integrations),
    }
}

/// Hold `agent` against everything the app needs. Exact either way: nothing it has is reported
/// missing, and nothing it lacks is left out (SC-005).
pub fn check(manifest: &Manifest, agent: &AgentFacts, names: &Names) -> Report {
    let mut met = vec![];
    let mut gaps = vec![];
    for (requirement, need) in needs(manifest, names) {
        match lacking(&requirement, &need, agent) {
            None => met.push(requirement.key()),
            Some((reason, kind)) => gaps.push(Gap {
                requirement: requirement.key(),
                reason,
                fix: Fix {
                    kind,
                    agent_id: agent.agent_id.clone(),
                },
                functions: need.functions.into_iter().collect(),
            }),
        }
    }
    Report {
        ready: gaps.is_empty(),
        gaps,
        met,
    }
}

/// What the agent has now: its tools as it last published them, its integrations, the names of
/// its secrets, its custom tools and its model. Whatever cannot be read counts as not there.
pub async fn facts(deps: &VizierDependencies, agent_id: &str) -> AgentFacts {
    let mut facts = AgentFacts {
        agent_id: agent_id.to_string(),
        ..Default::default()
    };
    let published =
        crate::agents::views::read_tool_names_from(&deps.transport.bus().state, agent_id).await;
    if let Some(published) = published {
        let mut tools = published.categories;
        match deps.storage.list_custom_tools(agent_id, false).await {
            Ok(custom) => {
                for tool in custom {
                    tools.entry(tool.name).or_insert(tool.category);
                }
            }
            Err(e) => tracing::warn!(agent_id, "could not list custom tools: {e}"),
        }
        facts.tools = Some(tools);
    }
    match deps.storage.list_agent_integrations(agent_id).await {
        Ok(integrations) => {
            for integration in integrations.into_iter().filter(|i| i.enabled) {
                match integration.family {
                    IntegrationFamily::Mcp => facts.servers.insert(integration.name),
                    IntegrationFamily::Addon => facts.addons.insert(integration.kind),
                    IntegrationFamily::Channel => false,
                };
            }
        }
        Err(e) => tracing::warn!(agent_id, "could not list integrations: {e}"),
    }
    match deps.storage.list_agent_secrets(agent_id).await {
        Ok(secrets) => facts.secrets = secrets.into_iter().map(|s| s.name).collect(),
        Err(e) => tracing::warn!(agent_id, "could not list secret names: {e}"),
    }
    if let Ok(Some(config)) = deps.storage.get_agent(agent_id).await {
        let custom = match deps.storage.get_custom_provider(&config.provider).await {
            Ok(custom) => custom,
            Err(e) => {
                tracing::warn!(agent_id, "could not read the model provider: {e}");
                None
            }
        };
        facts.vision = crate::catalogue::agent_can_view_images(&deps.catalogue, custom.as_ref(), &config);
    }
    facts
}

/// The report for each of `agents` against `manifest`, naming tools by what any of them offers.
pub async fn reports(
    deps: &VizierDependencies,
    manifest: &Manifest,
    agents: &[String],
) -> Vec<Report> {
    let mut all = Vec::with_capacity(agents.len());
    for agent in agents {
        all.push(facts(deps, agent).await);
    }
    let names = Names::of(deps.integration_kinds.addon_ids(), &all);
    all.iter()
        .map(|agent| check(manifest, agent, &names))
        .collect()
}

#[cfg(test)]
#[path = "requirements_tests.rs"]
mod tests;
