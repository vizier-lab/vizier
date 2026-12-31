//! How a hook reaches its plugin, and which hooks are on an agent's work.

use std::{collections::BTreeSet, sync::Arc};

use parking_lot::Mutex;
use serde_json::{Map, Value};

use super::{
    hooks::{AgentHook, Afterwards, Asks, Events, Gate, Who},
    host::{Plugins, Runner, Running},
    kind::meta,
    link::{LinkError, script},
    manifest::{Hook, Manifest, OnFailure, Point, ToolFilter},
};
use crate::{
    dependencies::VizierDependencies,
    integrations::{
        IntegrationTools,
        effective::{self, InUse},
    },
    schema::{
        AgentId,
        plugin::{Plugin, PluginEvent, PluginHealth},
    },
    secrets::SecretRedactor,
    storage::{VizierStorage, plugin::PluginStorage},
};

/// The hooks of `plugin` for one agent, which has set it up with `own`.
pub fn hooks_of(plugins: &Arc<Plugins>, plugin: &Plugin, agent: &AgentId, own: &Value) -> Vec<AgentHook> {
    let asks = Arc::new(PluginAsks {
        plugins: plugins.clone(),
        id: plugin.id.clone(),
        agent: agent.clone(),
        own: own.clone(),
        runner: Mutex::default(),
        afterwards: plugins.afterwards(&plugin.id),
    });
    with(&plugin.current.manifest, asks)
}

fn with(manifest: &Manifest, asks: Arc<dyn Asks>) -> Vec<AgentHook> {
    let (plugin, name): (Arc<str>, Arc<str>) = (manifest.id.as_str().into(), manifest.name.as_str().into());
    let hook = |hook: &Hook| AgentHook {
        plugin: plugin.clone(),
        name: name.clone(),
        hook: Arc::new(hook.clone()),
        required: false,
        asks: asks.clone(),
    };
    manifest.hooks.iter().map(hook).collect()
}

/// The plugin is looked up at each question, so a hook goes on with whatever runs by then.
struct PluginAsks {
    plugins: Arc<Plugins>,
    id: String,
    agent: AgentId,
    own: Value,
    /// Keeps a program of this agent's own there between two questions.
    runner: Mutex<Option<Arc<Runner>>>,
    afterwards: Arc<Afterwards>,
}

impl PluginAsks {
    fn runner(&self, running: &Running, settings: &Map<String, Value>) -> Option<Arc<Runner>> {
        let runner = running.runner(&self.agent, settings);
        *self.runner.lock() = runner.clone();
        runner
    }
}

#[async_trait::async_trait]
impl Asks for PluginAsks {
    async fn ask(&self, hook: &Hook, question: Value, who: &Who) -> Result<Value, LinkError> {
        let closed = |why: &str| LinkError::Closed(why.to_string());
        let running = self.plugins.get(&self.id).ok_or_else(|| closed("it isn't running"))?;
        let dir = running.dir().ok_or_else(|| closed("it isn't ready"))?;
        let settings = running.settings_for(&self.own);
        if let Some(file) = &hook.script {
            let input = question.as_object().cloned().unwrap_or_default();
            let bridge = Arc::new(crate::sandbox::NoToolsBridge);
            return script::run(&dir, file, input, settings, hook.timeout(), bridge, &running.output).await;
        }
        let runner = self.runner(&running, &settings).ok_or_else(|| closed("it has no program"))?;
        let meta = meta(&who.session, &who.asker, &settings);
        runner.open()?.ask("vizier/hook", question, meta, hook.timeout()).await
    }

    fn is_starting(&self, hook: &Hook) -> bool {
        let Some(running) = self.plugins.get(&self.id) else { return !self.plugins.is_read() };
        let health = match running.dir() {
            None => running.health(),
            Some(_) if hook.script.is_some() => return false,
            Some(_) => match self.runner(&running, &running.settings_for(&self.own)) {
                Some(runner) => runner.health(),
                None => return false,
            },
        };
        // One that stopped once is back in a moment.
        matches!(health, PluginHealth::Preparing | PluginHealth::Starting | PluginHealth::Restarting { failures: 1, .. })
    }

    fn afterwards(&self) -> Arc<Afterwards> {
        self.afterwards.clone()
    }
}

/// Stands in for a plugin that an agent must have and that can't be asked.
struct CannotAsk(&'static str);

#[async_trait::async_trait]
impl Asks for CannotAsk {
    async fn ask(&self, _: &Hook, _: Value, _: &Who) -> Result<Value, LinkError> {
        Err(LinkError::Closed(self.0.to_string()))
    }

    fn is_starting(&self, _: &Hook) -> bool {
        false
    }

    fn afterwards(&self) -> Arc<Afterwards> {
        Arc::default()
    }
}

/// A guard at every point, for a required plugin nobody here knows the hooks of.
fn unknown(id: &str) -> Vec<AgentHook> {
    let guard = |at| AgentHook {
        plugin: id.into(),
        name: id.into(),
        hook: Arc::new(Hook {
            id: "required".into(),
            at,
            tools: ToolFilter::All,
            guard: true,
            timeout: None,
            on_failure: OnFailure::Deny,
            after: false,
            with_sources: false,
            thoughts: true,
            script: None,
            tells_agent: None,
        }),
        required: true,
        asks: Arc::new(CannotAsk("it is required here, and isn't installed on this machine yet")),
    };
    Point::ALL.into_iter().filter(|at| *at != Point::Handover).map(guard).collect()
}

/// The gate for an agent's work with `layer`. A guard an administrator requires is on it whether
/// or not its plugin can be used, since work that it should judge must not go on without it.
pub async fn gate(deps: &VizierDependencies, layer: &IntegrationTools, in_use: &InUse) -> anyhow::Result<Gate> {
    assemble(deps, layer.hooks(), in_use).await
}

/// The gate for something done for `agent` outside of it, with the secrets to hide on the way.
pub async fn gate_of(deps: &VizierDependencies, agent: &AgentId) -> anyhow::Result<(Gate, Arc<SecretRedactor>)> {
    let in_use = effective::in_use(&deps.storage, &deps.integration_kinds, agent).await?;
    let installed = deps.plugins.installed();
    let mut hooks = vec![];
    for integration in &in_use.integrations {
        let plugin = installed.iter().find(|plugin| plugin.enabled && plugin.id == integration.kind);
        let usable = || deps.integration_kinds.get(&integration.kind).is_some_and(|kind| kind.missing(&integration.settings).is_empty());
        if let Some(plugin) = plugin.filter(|_| usable()) {
            hooks.extend(hooks_of(&deps.plugins, plugin, agent, &integration.settings));
        }
    }
    let secrets = in_use.integrations.iter().flat_map(|integration| integration.secret_values.iter().cloned());
    let redactor = Arc::new(SecretRedactor::with_values(secrets));
    Ok((assemble(deps, hooks, &in_use).await?, redactor))
}

async fn assemble(deps: &VizierDependencies, mut hooks: Vec<AgentHook>, in_use: &InUse) -> anyhow::Result<Gate> {
    let there: BTreeSet<Arc<str>> = hooks.iter().map(|hook| hook.plugin.clone()).collect();
    for hook in &mut hooks {
        hook.required = in_use.required.contains(hook.plugin.as_ref());
    }
    let absent = in_use.required.iter().filter(|id| !there.contains(id.as_str()) && deps.integration_kinds.fixed(id).is_none());
    for id in absent.filter(|id| deps.integration_kinds.missing_flag(id).is_none()) {
        let installed = deps.plugins.installed();
        let Some(plugin) = installed.iter().find(|plugin| plugin.id == *id) else {
            hooks.extend(unknown(id));
            continue;
        };
        let broken = Arc::new(CannotAsk("it is required here, and is turned off or not set up"));
        let guards = with(&plugin.current.manifest, broken).into_iter().filter(|hook| hook.hook.guard);
        hooks.extend(guards.map(|hook| AgentHook { required: true, ..hook }));
    }
    let order = if hooks.is_empty() { vec![] } else { deps.storage.hook_order().await? };
    Ok(Gate::new(hooks, &order, Arc::new(Stored(deps.storage.clone()))))
}

struct Stored(Arc<VizierStorage>);

#[async_trait::async_trait]
impl Events for Stored {
    async fn happened(&self, event: PluginEvent) {
        if let Err(e) = self.0.add_plugin_event(&event).await {
            tracing::warn!(plugin = %event.plugin, "what a hook did can't be written down: {e:#}");
        }
    }
}
